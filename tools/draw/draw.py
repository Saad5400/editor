"""Turn the bytes of one page's display list into a picture. Usage: draw.py page.bin fonts.txt fontdir out.png"""
import struct, sys
from fontTools.ttLib import TTFont
from fontTools.pens.recordingPen import DecomposingRecordingPen
from PIL import Image, ImageDraw, ImageChops

data = open(sys.argv[1], 'rb').read()
words = struct.unpack('<%di' % (len(data) // 4), data)
names = dict(line.split() for line in open(sys.argv[2]))
SCALE = 2.0  # pixels per point
W, H = int(595 * SCALE), int(842 * SCALE)
page = Image.new('RGB', (W, H), 'white')
at = 0
def take(n):
    global at
    got = words[at:at + n]; at += n; return got
magic, version, nfonts, nimages, nitems = take(5)
fonts = []
for _ in range(nfonts):
    raw = data[at * 4:at * 4 + 16]; at += 4
    digest = '%032x' % int.from_bytes(raw, 'little')
    font = TTFont(sys.argv[3] + '/' + names[digest])
    fonts.append((font, font.getGlyphSet(), font.getGlyphOrder(), font['head'].unitsPerEm))

# Pictures are not fetched: where each one stands is drawn as a grey box.
for _ in range(nimages):
    (length,) = take(1)
    at += (length + 3) // 4

def flatten(pen_value, steps=8):
    contours, current, last = [], [], None
    for op, pts in pen_value:
        if op == 'moveTo':
            current = [pts[0]]; last = pts[0]
        elif op == 'lineTo':
            current.append(pts[0]); last = pts[0]
        elif op == 'qCurveTo':
            # fontTools gives implied on-curve points between consecutive off-curve points
            offs, end = list(pts[:-1]), pts[-1]
            start = last
            for i, off in enumerate(offs):
                nxt = end if i == len(offs) - 1 else ((off[0] + offs[i + 1][0]) / 2, (off[1] + offs[i + 1][1]) / 2)
                for s in range(1, steps + 1):
                    t = s / steps
                    x = (1 - t) ** 2 * start[0] + 2 * (1 - t) * t * off[0] + t * t * nxt[0]
                    y = (1 - t) ** 2 * start[1] + 2 * (1 - t) * t * off[1] + t * t * nxt[1]
                    current.append((x, y))
                start = nxt
            last = end
        elif op == 'curveTo':
            p0, (p1, p2, p3) = last, pts
            for s in range(1, steps + 1):
                t = s / steps
                x = (1-t)**3*p0[0] + 3*(1-t)**2*t*p1[0] + 3*(1-t)*t*t*p2[0] + t**3*p3[0]
                y = (1-t)**3*p0[1] + 3*(1-t)**2*t*p1[1] + 3*(1-t)*t*t*p2[1] + t**3*p3[1]
                current.append((x, y))
            last = p3
        elif op in ('closePath', 'endPath'):
            if len(current) > 2: contours.append(current)
            current = []
    return contours

for _ in range(nitems):
    (tag,) = take(1)
    if tag == 1:
        index, size, color, x, y, count = take(6)
        font, glyphset, order, upem = fonts[index]
        rgb = ((color >> 24) & 255, (color >> 16) & 255, (color >> 8) & 255)
        mask = Image.new('1', (W, H), 0)
        for _ in range(count):
            gid, gx, gy = take(3)
            pen = DecomposingRecordingPen(glyphset)
            glyphset[order[gid]].draw(pen)
            k = size / 64 / upem * SCALE
            ox, oy = (x + gx) / 64 * SCALE, (y + gy) / 64 * SCALE
            for contour in flatten(pen.value):
                one = Image.new('1', (W, H), 0)
                ImageDraw.Draw(one).polygon([(ox + px * k, oy - py * k) for px, py in contour], fill=1)
                mask = ImageChops.logical_xor(mask, one)
        page.paste(rgb, (0, 0), mask)
    elif tag == 3:
        index, x, y, w, h = take(5)
        box = [x / 64 * SCALE, y / 64 * SCALE, (x + w) / 64 * SCALE, (y + h) / 64 * SCALE]
        ImageDraw.Draw(page).rectangle(box, fill=(225, 228, 232), outline=(150, 150, 150))
    elif tag == 2:
        x, y, w, h, color = take(5)
        rgb = ((color >> 24) & 255, (color >> 16) & 255, (color >> 8) & 255)
        box = [x / 64 * SCALE, y / 64 * SCALE, (x + w) / 64 * SCALE, (y + h) / 64 * SCALE]
        ImageDraw.Draw(page).rectangle(box, fill=rgb)
ImageDraw.Draw(page).rectangle([72 * SCALE, 72 * SCALE, (595 - 72) * SCALE, (842 - 72) * SCALE], outline=(200, 220, 255))
page.save(sys.argv[4])
print('items', nitems)
