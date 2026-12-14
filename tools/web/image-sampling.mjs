import assert from 'node:assert/strict';
import { test } from 'node:test';
import { fineStroke, glyphOrigin, magnified, pageContext, sample } from '../../shell/image-sampling.js';

function draw(data, x, width) {
    const source = { data, width: data.length / 4, height: 1 };
    const output = { width: Math.ceil(x + width), height: 1, data: new Uint8ClampedArray(Math.ceil(x + width) * 4) };
    sample(source, output, x, 0, width, 1);
    return Array.from(output.data);
}

test('a half-pixel edge gets half the opacity on both sides', () => {
    const out = draw([30, 90, 140, 255], 0.5, 2);
    assert.deepEqual(out, [30, 90, 140, 128, 30, 90, 140, 255, 30, 90, 140, 128]);
});

test('a transparent colour never bleeds into a pen stroke', () => {
    const out = draw([255, 0, 0, 0, 15, 55, 95, 255], 0, 3);
    assert.deepEqual(out, [0, 0, 0, 0, 15, 55, 95, 128, 15, 55, 95, 255]);
});

test('a fractional stroke is sampled at pixel centres without rounding its location', () => {
    const data = [0, 0, 0, 0, 0, 0, 0, 255, 0, 0, 0, 0];
    const out = draw(data, 0.78, 3 * 2.94);
    for (let i = 0; i < out.length / 4; i++) {
        const distance = Math.abs((i + 0.5 - 0.78) / 2.94 - 1.5);
        assert.equal(out[i * 4 + 3], Math.round(255 * Math.max(0, 1 - distance)));
    }
});

test('large pages and downscales stay on the native drawing path', () => {
    const image = { naturalWidth: 100, naturalHeight: 100 };
    assert.equal(magnified(null, image, 0, 0, 80, 80), false);
    assert.equal(magnified(null, image, 0, 0, 2000, 2000), false);
});

test('the raster cache follows visible canvases and is bounded per page', () => {
    let copies = 0;
    const source = {
        drawImage() { copies++; },
        getImageData: () => ({ data: new Uint8ClampedArray([1, 2, 3, 255]) }),
        createImageData: (width, height) => ({ width, height, data: new Uint8ClampedArray(width * height * 4) }),
        putImageData() {},
    };
    const ownerDocument = { createElement: () => ({ getContext: () => source }) };
    const images = Array.from({length: 9}, () => ({ownerDocument, naturalWidth: 1, naturalHeight: 1}));
    const page = () => ({ setTransform() {}, drawImage() {} });
    const first = page();
    magnified(first, images[0], 0, 0, 4, 4);
    magnified(first, images[0], 5, 6, 4, 4);
    assert.equal(copies, 1);
    for (const image of images.slice(1)) magnified(first, image, 0, 0, 4, 4);
    magnified(first, images[0], 0, 0, 4, 4);
    assert.equal(copies, 10);
    magnified(page(), images[0], 0, 0, 4, 4);
    assert.equal(copies, 11);
});

function sheet(defaultShades, alternateShades) {
    let probes = 0;
    const ownerDocument = {
        createElement: () => ({
            getContext: (_, options) => {
                probes++;
                const shades = options?.willReadFrequently ? alternateShades : defaultShades;
                return {
                    beginPath() {}, moveTo() {}, lineTo() {}, fill() {},
                    getImageData() {
                        if (shades === 0) throw new Error('Canvas readback disabled');
                        return { data: Uint8ClampedArray.from({length: 256}, (_, i) => Math.floor(i / 4) % shades) };
                    },
                };
            },
        }),
    };
    return { ownerDocument, getContext: (_, options) => Boolean(options?.willReadFrequently), probes: () => probes };
}

test('use the alternate rasterizer only when it improves coarse glyph edges', () => {
    const coarse = sheet(5, 64);
    assert.equal(pageContext(coarse), true);
    assert.equal(pageContext(coarse), true);
    assert.equal(coarse.probes(), 2);
    assert.equal(pageContext(sheet(5, 5)), false);
    const precise = sheet(64, 64);
    assert.equal(pageContext(precise), false);
    assert.equal(precise.probes(), 1);
    assert.equal(pageContext(sheet(0, 64)), false);
});

test('glyphs use the nearest quarter pixel without bias at a tie', () => {
    assert.equal(glyphOrigin(557.65625), 557.75);
    assert.equal(glyphOrigin(478.375), 478.375);
    assert.equal(glyphOrigin(552.625), 552.625);
    for (let i = -128; i <= 128; i++) {
        const x = i / 32;
        assert.equal(glyphOrigin(x) + glyphOrigin(-x), 0);
        assert.ok(Math.abs(glyphOrigin(x) - x) < 0.125);
        assert.equal(glyphOrigin(x + 1), glyphOrigin(x) + 1);
    }
});

test('thin synthetic bold strokes share a double-resolution tile with their fill', () => {
    const calls = [];
    const ink = {
        setTransform(...args) { calls.push(['transform', ...args]); },
        clearRect(...args) { calls.push(['clear', ...args]); },
        fill(path) { calls.push(['fill', path]); },
        stroke(path) { calls.push(['stroke', path]); },
    };
    let allocated = 0;
    const ownerDocument = {
        createElement() {
            allocated++;
            ink.canvas = { getContext: () => ink };
            return ink.canvas;
        },
    };
    const context = {
        canvas: { ownerDocument }, lineWidth: 32, fillStyle: '#174f68',
        setTransform: ink.setTransform,
        drawImage(canvas, ...args) { assert.equal(canvas, ink.canvas); calls.push(['draw', ...args]); },
    };
    const paint = (size, box) => fineStroke(context, 'stem', box, size, 0, 10.25, 30);
    const box = [-16, -128, 64, 512];
    assert.equal(paint(1 / 32, box), false);
    assert.equal(paint(1 / 64, undefined), false);
    assert.equal(paint(1 / 64, [0, 0, 5000, 10]), false);
    assert.equal(allocated, 0);
    assert.equal(paint(1 / 64, box), true);
    assert.deepEqual(calls, [
        ['transform', 1, 0, 0, 1, 0, 0], ['clear', 0, 0, 8, 24],
        ['transform', 1 / 32, 0, 0, -1 / 32, 2.5, 18],
        ['fill', 'stem'], ['stroke', 'stem'],
        ['transform', 1, 0, 0, 1, 0, 0], ['draw', 0, 0, 8, 24, 9, 21, 4, 12],
    ]);
    assert.equal(ink.strokeStyle, context.fillStyle);
    assert.equal(ink.lineWidth, context.lineWidth);
    assert.equal(paint(1 / 64, box), true);
    assert.equal(allocated, 1);
});
