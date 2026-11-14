<script setup lang="ts">
// The editor in a Vue page: a thin wrapper over the `<ed-editor>` element of the editor's shell.
// Serve the editor's `shell/` directory (with `shell/pkg`, its build) as static files and point
// `shell` at it. Not run by the editor's own checks: the element it wraps is.
import { onBeforeUnmount, onMounted, ref, shallowRef } from 'vue';

const props = withDefaults(
    defineProps<{
        // The address the shell's files are served under, without a trailing slash.
        shell: string;
        // Where browsers reach the rooms: `wss://…`. Leave out for a document of the page alone.
        server?: string;
        // The document's name on the server: letters, digits, - and _.
        doc?: string;
        // An address of the application that answers a fresh pass as text.
        passUrl?: string;
        // `auto`: on a telephone the document is shown to be read, not as it is printed.
        reading?: 'auto' | boolean;
        // The name this user's suggestions and comments are made under.
        who?: string;
        fonts?: { family: string; url: string; bold?: boolean; italic?: boolean }[];
        // Keeps a picture the user pasted or dropped and resolves with its address.
        upload?: (file: File) => Promise<string>;
        // The name shown over another user's caret, from who the pass says they are.
        names?: (who: string) => string;
        // The words on the menu a finger gets beside what it picked.
        words?: { copy?: string; cut?: string; paste?: string; all?: string };
        // The application's own box for a link's address: given the one there is, answers the new
        // one, '' for none, null for never mind.
        askLink?: (now: string) => string | null | Promise<string | null>;
        // The ready bar of buttons over the pages: `true` for the usual ones, or their names.
        toolbar?: boolean | string[];
        // What the bar holds where names are not enough, and words of it said otherwise.
        tools?: unknown[];
        toolWords?: Record<string, string>;
        // The ready menus on the pages: `true`, or what `menus()` takes (which parts, their entries).
        menus?: boolean | Record<string, unknown>;
        // An editor that offers less: `text`, `plain`, or `pages` for a contract that is a PDF.
        profile?: 'text' | 'plain' | 'pages';
        // Words shown while the document is empty, and in the empty paragraph the caret stands in.
        placeholder?: string;
        hint?: string;
        // The language of the bar's and the menus' words.
        lang?: 'ar' | 'en';
        // Spelling checked as it is written: `true`, or what `speller()` takes (dictionaries, words left alone).
        spelling?: boolean | Record<string, unknown>;
        // A ruler over the pages: `true` (centimetres) or `'in'`.
        ruler?: boolean | 'in';
        // Finding and replacing words (Ctrl+F, Ctrl+H) is there unless this says `false`; an
        // object is what `finder()` takes (its words, `replace: false`).
        find?: boolean | Record<string, unknown>;
    }>(),
    { fonts: () => [], reading: 'auto', lang: 'ar' },
);

const emit = defineEmits<{
    ready: [editor: { view: any; link: any; seat: string | null }];
    // The pages took the keyboard, or gave it up.
    focused: [focused: boolean];
    change: [change: any];
    field: [field: any];
    people: [people: { name: string; color: string }[]];
    state: [state: { state: 'live' | 'away' | 'refused'; reason?: string }];
    // The application gave the user another seat while they were in the room.
    seat: [seat: string];
    failed: [reason: string];
}>();

const host = ref<HTMLElement | null>(null);
const view = shallowRef<any>(null);
let element: any = null;

// What a parent calls through a template ref: `editor.value.run('toggle-bold')`.
defineExpose({
    view,
    run: (name: string, args: Record<string, unknown> = {}) => view.value?.run(name, args),
    ask: (name: string, args: Record<string, unknown> = {}) => view.value?.ask(name, args) ?? [],
    // Several commands as one step to take back.
    together: (work: () => unknown) => view.value?.together(work),
    // The whole document as words alone, and as HTML for a reader.
    text: () => view.value?.text() ?? '',
    html: () => view.value?.html() ?? '',
    // Words looked for (how many places), the titles listed at the caret, and what the document holds.
    find: (words: string, options: Record<string, unknown> = {}) => view.value?.find(words, options) ?? 0,
    contents: () => view.value?.contents() ?? 0,
    count: () => view.value?.count() ?? null,
    // The document as bytes to keep, for an editor with no server; places to fill, led through with Tab.
    snapshot: () => view.value?.snapshot() ?? null,
    // The document as it would read with every suggestion taken (or left): bytes for a reader's editor.
    asIfAnswered: (taken = true) => view.value?.asIfAnswered(taken) ?? null,
    stops: (places: { ref: string; from: number; to: number }[] = []) => view.value?.stops(places) ?? false,
    // A clause shown as its title alone to this user, or whole again; the ids of those folded.
    fold: (id: string, on = true) => view.value?.fold(id, on) ?? false,
    folded: () => view.value?.folded() ?? [],
});

onMounted(async () => {
    await import(/* @vite-ignore */ `${props.shell}/element.js`);
    element = document.createElement('ed-editor');
    const said: Record<string, string | undefined> = {
        server: props.server,
        doc: props.doc,
        'pass-url': props.passUrl,
        who: props.who,
        reading: props.reading === 'auto' ? 'auto' : props.reading ? 'true' : undefined,
        fonts: JSON.stringify(props.fonts),
        profile: props.profile,
        placeholder: props.placeholder,
        hint: props.hint,
        lang: props.lang,
    };
    if (props.toolbar) {
        element.setAttribute('toolbar', Array.isArray(props.toolbar) ? props.toolbar.join(' ') : '');
    }
    if (props.menus) {
        element.setAttribute('menus', '');
        element.menuOptions = props.menus === true ? null : props.menus;
    }
    if (props.spelling) {
        element.setAttribute('spelling', '');
        element.spellOptions = props.spelling === true ? null : props.spelling;
    }
    if (props.ruler) {
        element.setAttribute('ruler', props.ruler === 'in' ? 'in' : '');
    }
    if (props.find === false) {
        element.setAttribute('find', 'off');
    } else if (props.find && props.find !== true) {
        element.findOptions = props.find;
    }
    element.tools = props.tools ?? null;
    element.toolWords = props.toolWords ?? null;
    for (const [name, value] of Object.entries(said)) {
        if (value) {
            element.setAttribute(name, value);
        }
    }
    element.upload = props.upload ?? null;
    element.names = props.names ?? null;
    element.words = props.words ?? null;
    element.askLink = props.askLink ?? null;
    element.style.height = '100%';
    element.addEventListener('ready', (event: CustomEvent) => {
        view.value = event.detail.view;
        emit('ready', event.detail);
    });
    element.addEventListener('change', (event: CustomEvent) => emit('change', event.detail));
    element.addEventListener('field', (event: CustomEvent) => emit('field', event.detail));
    element.addEventListener('focused', (event: CustomEvent) => emit('focused', event.detail.focused));
    element.addEventListener('people', (event: CustomEvent) => emit('people', event.detail));
    element.addEventListener('state', (event: CustomEvent) => emit('state', event.detail));
    element.addEventListener('seat', (event: CustomEvent) => emit('seat', event.detail.seat));
    element.addEventListener('failed', (event: CustomEvent) => emit('failed', event.detail.reason));
    host.value?.append(element);
});

onBeforeUnmount(() => {
    element?.remove();
    view.value = null;
});
</script>

<template>
    <div
        ref="host"
        class="h-full"
    />
</template>
