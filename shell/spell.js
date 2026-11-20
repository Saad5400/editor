// Spelling checked as it is written, ready to use: `speller(view)` draws a line under every
// word of the pages in the window that no dictionary knows, and — where the ready menus are on —
// offers at the other button of the mouse the words it may have been meant to be.
//
//   const spelling = await speller(view);                    // Arabic and English, as they come
//   const spelling = await speller(view, { languages: { en: { aff: '/dict/en_GB.aff', dic: '/dict/en_GB.dic' } } });
//
// The pages are drawn by the editor, so the browser's own spelling sees none of their words;
// this does, with Hunspell's dictionaries — the two files a language has there, its rules
// (`.aff`) and its words (`.dic`) — read by a small program of its own that is fetched only
// here (`spell-pkg`, built by `cargo xtask web`). `languages`: for `ar` and `en`, where the two
// files are had from, or `false` to leave the language unchecked; the ones that come with the
// editor are in `dictionaries/`. `color`: the line's (red, green, blue, how solid). `ignored`:
// words to leave alone from the start; `onIgnore(word)` is told each word the user says to
// leave alone, for an application that keeps them. `shown: false` checks without drawing the lines
// (`spelling.show(on)` changes it); the line's colour is also `--ed-spell-color` of the page's CSS.
//
// Answers `{ check(), known(word), suggest(word), ignore(word), wordAt(page, x, y), show(on), shown, destroy() }`.

import { Request } from './wire.js';

/** The group the lines are drawn as. */
const GROUP = 'not spelt as any word known';
/** A word: letters with the signs written on them, and an apostrophe inside. */
const WORD = /[\p{L}\p{M}]+(?:['’][\p{L}\p{M}]+)*/gu;
const ARABIC = /[؀-ۿݐ-ݿﭐ-﷿ﹰ-﻿]/;
const LATIN = /^[A-Za-zÀ-ɏ'’]+$/;
/** The most words looked at in one go: more than a few pages hold. */
const MOST = 20000;

export async function speller(view, options = {}) {
    const here = new URL('.', import.meta.url);
    const { default: start, Speller } = await import(new URL('spell-pkg/ed_spell_wasm.js', here).href);
    await start();
    const words = (url) => fetch(url).then((got) => (got.ok ? got.text() : Promise.reject(new Error(`no dictionary at ${url}`))));
    const base = new URL('../dictionaries/', here);
    const asked = { ar: { aff: new URL('ar.aff', base).href, dic: new URL('ar.dic', base).href }, en: { aff: new URL('en_US.aff', base).href, dic: new URL('en_US.dic', base).href }, ...options.languages };
    const books = {};
    await Promise.all(
        Object.entries(asked).map(async ([lang, files]) => {
            if (!files) {
                return;
            }
            const [aff, dic] = await Promise.all([words(files.aff), words(files.dic)]);
            const book = Speller.open(aff, dic);
            if (book) {
                books[lang] = book;
            }
        }),
    );
    // The line's colour: as asked, or as the page's CSS says it (`--ed-spell-color`), or red.
    const painted = (() => {
        const said = getComputedStyle(view.host).getPropertyValue('--ed-spell-color').trim();
        const painter = said ? view.host.ownerDocument.createElement('canvas').getContext('2d') : null;
        if (!painter) {
            return null;
        }
        painter.fillStyle = said;
        const ink = painter.fillStyle;
        const hex = /^#([0-9a-f]{6})$/i.exec(ink);
        const rgba = /^rgba\((\d+),\s*(\d+),\s*(\d+),\s*([\d.]+)\)$/.exec(ink);
        if (hex) {
            return ((parseInt(hex[1], 16) << 8) | 0xff) >>> 0;
        }
        return rgba ? ((rgba[1] << 24) | (rgba[2] << 16) | (rgba[3] << 8) | Math.round(Number(rgba[4]) * 255)) >>> 0 : null;
    })();
    const color = options.color ?? painted ?? 0xe03131ff;
    // Whether the lines are drawn: `spelling.show(false)` takes them away and leaves the words checked.
    let showing = options.shown !== false;
    const ignored = new Set((options.ignored ?? []).map((word) => word.toLowerCase()));
    // What was asked of a dictionary before is not asked again.
    const seen = new Map();
    /** The dictionary a word is looked up in, and the word as that dictionary writes words. */
    const lookedUp = (word) => {
        if (ARABIC.test(word)) {
            // A lengthened join is no letter.
            return ['ar', word.replaceAll('ـ', '')];
        }
        return LATIN.test(word) ? ['en', word.replaceAll('’', "'")] : [null, word];
    };
    /** Which of some words are known: asked of each language's dictionary once, all together. */
    const settle = (list) => {
        const byLang = {};
        for (const word of list) {
            if (seen.has(word)) {
                continue;
            }
            const [lang, as] = lookedUp(word);
            // A word of a language that is not checked, a single letter, a word all in capitals
            // or one a user said to leave alone is let be.
            if (!books[lang] || [...as].length < 2 || (lang === 'en' && as === as.toUpperCase())) {
                seen.set(word, true);
                continue;
            }
            (byLang[lang] ??= []).push([word, as]);
        }
        for (const [lang, pairs] of Object.entries(byLang)) {
            const found = books[lang].check(pairs.map(([, as]) => as).join('\n'));
            pairs.forEach(([word], at) => seen.set(word, found[at] === 1));
        }
    };
    const known = (word) => {
        settle([word]);
        return seen.get(word) !== false || ignored.has(word.toLowerCase());
    };
    const suggest = (word) => {
        const [lang, as] = lookedUp(word);
        return books[lang] ? books[lang].suggest(as).split('\n').filter(Boolean) : [];
    };

    let waiting = 0;
    let gone = false;
    /** Look at the words of the pages in the window and draw the lines anew. */
    const check = () => {
        if (gone) {
            return 0;
        }
        const found = [];
        for (const page of view.shown.keys()) {
            for (const block of view.ask('blocks', { 'on-page': page }) ?? []) {
                for (const hit of block.text.matchAll(WORD)) {
                    found.push([block.index, hit.index, hit.index + hit[0].length, hit[0]]);
                    if (found.length >= MOST) {
                        break;
                    }
                }
            }
        }
        settle(found.map(([, , , word]) => word));
        const wrong = showing ? found.filter(([, , , word]) => seen.get(word) === false && !ignored.has(word.toLowerCase())) : [];
        const request = new Request().str(GROUP).word(color).word(wrong.length);
        for (const [index, from, to] of wrong) {
            request.word(index).word(from).word(to);
        }
        const shown = view.engine.underline(request.encode());
        view.draw();
        return shown;
    };
    // A while after the last change, or when other pages come into the window.
    const later = (soon) => {
        clearTimeout(waiting);
        waiting = setTimeout(check, soon);
    };
    const stop = view.onChange((change) => change.docChanged && later(400));
    const scrolled = () => later(150);
    view.host.addEventListener('scroll', scrolled);

    const spelling = {
        check,
        known,
        suggest,
        /** Draw the lines under words not known, or with `false` none; the words are checked either way. */
        show(on = true) {
            showing = on !== false;
            check();
        },
        /** Whether the lines are drawn. */
        get shown() {
            return showing;
        },
        /** Leave a word alone from now on, however it is spelt. */
        ignore(word) {
            ignored.add(word.toLowerCase());
            options.onIgnore?.(word);
            check();
        },
        /**
         * The word at a place of a page, if it is one that is not known: the word is picked — so
         * that what is chosen for it takes its place — and told with what it may have been meant
         * to be. Null, with what was picked left as it was, for any other place.
         */
        wordAt(page, x, y) {
            const before = view.engine.selection();
            view.send(new Request().pick(page, x, y, 0));
            const word = view.engine.picked_text();
            if (word && WORD.test(word) && word.match(WORD)?.[0] === word && !known(word)) {
                WORD.lastIndex = 0;
                return { word, suggestions: suggest(word) };
            }
            WORD.lastIndex = 0;
            if (before.length) {
                view.send(new Request().select(before));
            }
            return null;
        },
        destroy() {
            gone = true;
            clearTimeout(waiting);
            stop();
            view.host.removeEventListener('scroll', scrolled);
            view.engine.underline(new Request().str(GROUP).word(color).word(0).encode());
            if (view.spelling === spelling) {
                view.spelling = null;
            }
            view.draw();
        },
    };
    view.spelling = spelling;
    check();
    return spelling;
}
