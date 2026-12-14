// Canvas drawImage can quantize interpolation weights for magnified pictures. On a small
// source this changes the weight of a whole pen stroke at fractional zoom. Sample at the
// destination pixel centres and account for the area covered at the rectangle's edges.
const pages = new WeakMap();

function read(image) {
    const { naturalWidth: width, naturalHeight: height } = image;
    const canvas = image.ownerDocument.createElement('canvas');
    canvas.width = width;
    canvas.height = height;
    const context = canvas.getContext('2d', { willReadFrequently: true });
    if (!context) return null;
    context.drawImage(image, 0, 0);
    let data;
    try {
        data = context.getImageData(0, 0, width, height).data;
    } catch (error) {
        // An origin-restricted picture may be drawn but never read.
        if (error.name === 'SecurityError') return null;
        throw error;
    }
    return { data, width, height, canvas, context };
}

function axis(start, size, length, i) {
    const centre = (i + 0.5 - start) * length / size - 0.5;
    const p = Math.max(0, Math.min(length - 1, centre));
    const first = Math.floor(p);
    const coverage = Math.min(1, i + 1 - start, start + size - i);
    return { first, last: Math.min(first + 1, length - 1), weight: p - first, coverage };
}

// The input and output are straight RGBA. Interpolate colours with premultiplied
// alpha so transparent pixels cannot add a fringe around signatures.
export function sample(source, output, x, y, w, h) {
    const { data, width, height } = source;
    const columns = Array.from({ length: output.width }, (_, i) => axis(x, w, width, i));
    let at = 0;
    for (let row = 0; row < output.height; row++) {
        const v = axis(y, h, height, row);
        const top = v.first * width * 4;
        const bottom = v.last * width * 4;
        for (const u of columns) {
            const left = u.first * 4;
            const right = u.last * 4;
            const a = data[top + left + 3] * (1 - u.weight) * (1 - v.weight);
            const b = data[top + right + 3] * u.weight * (1 - v.weight);
            const c = data[bottom + left + 3] * (1 - u.weight) * v.weight;
            const d = data[bottom + right + 3] * u.weight * v.weight;
            const alpha = a + b + c + d;
            if (alpha > 0) {
                for (let k = 0; k < 3; k++) {
                    output.data[at + k] = (a * data[top + left + k] + b * data[top + right + k]
                        + c * data[bottom + left + k] + d * data[bottom + right + k]) / alpha;
                }
                output.data[at + 3] = alpha * u.coverage * v.coverage;
            }
            at += 4;
        }
    }
}

// Keep downsampling, full-page scans and large rasters on the browser's native path.
// Limit each visible canvas to eight sources, one raster each. Scrolling the canvas
// out of the viewport releases its cache even if the document keeps the image alive.
export function magnified(context, image, x, y, w, h) {
    if (w <= image.naturalWidth || h <= image.naturalHeight || !image.naturalWidth || !image.naturalHeight
        || w * h > 256 * 1024 || w > 4096 || h > 4096) return false;
    if (/^(?:data:image\/(?:gif|webp);)|\.(?:gif|webp)(?:[?#]|$)/i.test(image.src)) return false;
    if (!pages.has(context)) pages.set(context, new Map());
    const sources = pages.get(context);
    if (!sources.has(image)) {
        if (sources.size >= 8) sources.delete(sources.keys().next().value);
        sources.set(image, read(image));
    }
    const source = sources.get(image);
    if (!source) return false;
    const left = Math.floor(x);
    const top = Math.floor(y);
    const key = [x - left, y - top, w, h].join('/');
    if (source.key !== key) {
        const canvas = source.canvas;
        canvas.width = Math.ceil(x + w) - left;
        canvas.height = Math.ceil(y + h) - top;
        const pixels = source.context.createImageData(canvas.width, canvas.height);
        sample(source, pixels, x - left, y - top, w, h);
        source.context.putImageData(pixels, 0, 0);
        source.key = key;
    }
    context.setTransform(1, 0, 0, 1, 0, 0);
    context.drawImage(source.canvas, left, top);
    return true;
}

// Some accelerated canvases quantize all the edges in a glyph to four
// coverage steps. Check a shallow diagonal once per document, using a
// page-sized surface because small canvases can use a different renderer.
// No document content is read. Only the choice of context is retained.
const pageOptions = new WeakMap();
const software = { willReadFrequently: true };

function edgeLevels(doc, options) {
    const canvas = doc.createElement('canvas');
    try {
        canvas.width = canvas.height = 512;
        const ctx = canvas.getContext('2d', options);
        if (!ctx) return 0;
        ctx.beginPath();
        ctx.moveTo(0, 0);
        ctx.lineTo(64, 1);
        ctx.lineTo(0, 1);
        ctx.fill();
        const data = ctx.getImageData(0, 0, 64, 1).data;
        const alpha = new Set();
        for (let i = 3; i < data.length; i += 4) alpha.add(data[i]);
        return alpha.size;
    } catch {
        return 0;
    } finally {
        canvas.width = canvas.height = 0;
    }
}

export function pageContext(canvas) {
    const doc = canvas.ownerDocument;
    if (!pageOptions.has(doc)) {
        const levels = edgeLevels(doc);
        const preferSoftware = levels > 0 && levels < 16 && edgeLevels(doc, software) > levels;
        pageOptions.set(doc, preferSoftware ? software : undefined);
    }
    return canvas.getContext('2d', pageOptions.get(doc));
}

// Use four horizontal subpixel positions per device pixel so repeated
// stems have consistent coverage, as in subpixel PDF text rasterization.
// At a tie neither phase is closer. Keep the exact origin instead of
// pushing the stem to one side. Layout and caret positions stay exact.
export function glyphOrigin(x) {
    const phase = x * 4;
    const nearest = Math.round(phase) + 0; // Normalize negative zero near the left edge.
    return Math.abs(phase - nearest) === 0.5 ? x : nearest / 4;
}

// At less than one pixel, a canvas can paint a stroke as a translucent
// hairline over a separately antialiased fill. Resolve both together at
// twice the resolution. Use a single small scratch surface per document.
const tiles = new WeakMap();

export function fineStroke(context, path, bounds, size, lean, x, y) {
    const weight = size * context.lineWidth;
    if (weight >= 1 || !bounds) return false;
    const doc = context.canvas.ownerDocument;
    if (!doc) return false;
    const [minX, minY, maxX, maxY] = bounds;
    const skew = Math.abs(lean) * Math.max(Math.abs(minY), Math.abs(maxY));
    const left = Math.floor(x + size * (minX - skew)) - 1;
    const top = Math.floor(y - size * maxY) - 1;
    const w = Math.ceil(x + size * (maxX + skew)) + 1 - left;
    const h = Math.ceil(y - size * minY) + 1 - top;
    if (!(w > 0 && h > 0 && w <= 64 && h <= 64)) return false;
    if (!tiles.has(doc)) {
        const tile = doc.createElement('canvas');
        tile.width = tile.height = 128;
        tiles.set(doc, tile.getContext('2d', software));
    }
    const ink = tiles.get(doc);
    if (!ink) return false;
    ink.setTransform(1, 0, 0, 1, 0, 0);
    ink.clearRect(0, 0, 2 * w, 2 * h);
    ink.fillStyle = ink.strokeStyle = context.fillStyle;
    ink.lineJoin = 'round';
    ink.lineWidth = context.lineWidth;
    ink.setTransform(2 * size, 0, 2 * lean * size, -2 * size, 2 * (x - left), 2 * (y - top));
    ink.fill(path);
    ink.stroke(path);
    context.setTransform(1, 0, 0, 1, 0, 0);
    context.drawImage(ink.canvas, 0, 0, 2 * w, 2 * h, left, top, w, h);
    return true;
}
