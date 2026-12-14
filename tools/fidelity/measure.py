"""How far a PDF made of a document is from the original, page by page, at one resolution and before any correction.

Usage: measure.py <original.pdf> <result.pdf> <directory> [--dpi 100] [--fields original.json result.json] [--name label]

Each page of the result is laid over the page of the same number of the original, both drawn by Poppler at the same
dots per inch; nothing is moved, scaled or fitted. Per page:
- ink: how much of each one's ink has ink of the other within RADIUS dots (recall, precision, their F score);
- drift: how far down the result's lines stand from the original's (the shift that best lays their rows of ink over
  each other), in points;
- missing / extra: words of the original's page not on the result's, and the other way, as shares of its words;
- order: the share of the original's words, read as they stand (right to left on a line that is mostly Arabic), that
  the result has in the same order (longest common run, as difflib finds it);
- reversed: lines of the result whose words read better from the wrong side: text laid in the wrong direction.
Over the whole file: words lost anywhere (not only moved to another page), page counts, and fields and signatures:
the page each stands on and how far its box is from the original's. Writes report.json, report.txt and, for the
worst pages, a picture each: black where both have ink, red where only the original has, blue only the result.
"""
import difflib, json, re, subprocess, sys, tempfile, unicodedata
from collections import Counter
from pathlib import Path

import numpy as np
from PIL import Image, ImageFilter

RADIUS = 2
DPI = 100
ARABIC = re.compile('[؀-ۿݐ-ݿﭐ-﷿ﹰ-﻿]')
MARKS = dict.fromkeys(map(ord, '‎‏‪‫‬‭‮⁦⁧⁨⁩ـ'), None)


def pictures(pdf, dpi, into, name):
    subprocess.run(['pdftoppm', '-r', str(dpi), '-gray', '-png', str(pdf), str(into / name)], check=True, capture_output=True)
    return sorted(into.glob(f'{name}-*.png'), key=lambda path: int(path.stem.rsplit('-', 1)[1]))


def canon(word):
    """A word as both sides can agree on it: its letters' plain forms, no marks or stops at its ends; a right-to-left
    word whichever way round the reader gave its letters."""
    word = unicodedata.normalize('NFKC', word).translate(MARKS)
    word = ''.join(c for c in word if not unicodedata.combining(c)).strip('.,،:;؛()[]«»"\'!?؟-—–')
    if ARABIC.search(word):
        word = min(word, word[::-1])
    return word


def tokens(text):
    """The words of a text as lines_of gives those of a page."""
    return [word for word in map(canon, re.findall(r'\w+', unicodedata.normalize('NFKC', text))) if word]


def lines_of(pdf):
    """Each page's lines, top to bottom, each a list of (word, xMin, xMax) and whether it reads right to left."""
    xml = subprocess.run(['pdftotext', '-bbox-layout', str(pdf), '-'], capture_output=True, text=True, check=True).stdout
    pages = []
    for page in re.findall(r'<page [^>]*>(.*?)</page>', xml, re.S):
        lines = []
        for line in re.findall(r'<line [^>]*>(.*?)</line>', page, re.S):
            # Readers part words at different stops and signs: each run of letters or digits is a word here,
            # standing where it stands within what the reader gave, whose letters are in the order they are seen.
            words = []
            for x0, y0, x1, y1, text in re.findall(r'<word xMin="([\d.-]+)" yMin="([\d.-]+)" xMax="([\d.-]+)" yMax="([\d.-]+)">([^<]*)</word>', line):
                found = re.findall(r'\w+', unicodedata.normalize('NFKC', text.replace('&amp;', '&')))
                step = (float(x1) - float(x0)) / max(1, len(found))
                words += [(canon(token), float(x0) + step * at, float(x0) + step * (at + 1), float(y0)) for at, token in enumerate(found)]
            words = [word for word in words if word[0]]
            if words:
                arabic = sum(bool(ARABIC.search(word[0])) for word in words)
                lines.append((words, arabic * 2 > len(words)))
        lines.sort(key=lambda line: min(word[3] for word in line[0]))
        pages.append(lines)
    return pages


def read_order(lines):
    """The words of a page as they are read from where they stand: right to left on a right-to-left line."""
    return [word[0] for words, rtl in lines for word in sorted(words, key=lambda word: -word[2] if rtl else word[1])]


def reversed_lines(original, result):
    """Lines of the result whose neighbouring words are the original's neighbours more often read the wrong way."""
    pairs = Counter(zip(original, original[1:]))
    count = 0
    for words, rtl in result:
        if len(words) < 3:
            continue
        right = [word[0] for word in sorted(words, key=lambda word: -word[2] if rtl else word[1])]
        wrong = right[::-1]
        agree = lambda seq: sum(pairs[pair] > 0 for pair in zip(seq, seq[1:]))
        if agree(wrong) >= 3 and agree(wrong) > 2 * agree(right):
            count += 1
    return count


def ink(path, size=None):
    image = Image.open(path).convert('L')
    if size and image.size != size:
        padded = Image.new('L', size, 255)
        padded.paste(image, (0, 0))
        image = padded
    return image.point(lambda value: 255 if value < 160 else 0)


def ink_scores(a, b):
    near = lambda image: np.asarray(image.filter(ImageFilter.MaxFilter(RADIUS * 2 + 1))) > 0
    ia, ib = np.asarray(a) > 0, np.asarray(b) > 0
    na, nb = int(ia.sum()), int(ib.sum())
    if not na and not nb:
        return 1.0, 1.0, 1.0
    recall = float((ia & near(b)).sum() / na) if na else 0.0
    precision = float((ib & near(a)).sum() / nb) if nb else 0.0
    f = 2 * recall * precision / (recall + precision) if recall + precision else 0.0
    return recall, precision, f


def drift(a, b, dpi):
    """The shift down, in points, that lays the result's rows of ink best over the original's."""
    ra, rb = (np.asarray(image).astype(bool).sum(axis=1).astype(float) for image in (a, b))
    if not ra.any() or not rb.any():
        return 0.0
    most = int(dpi * 1.5)
    best, at = -1.0, 0
    for shift in range(-most, most + 1):
        x, y = (ra[max(0, -shift):len(ra) - max(0, shift)], rb[max(0, shift):len(rb) - max(0, -shift)])
        score = float(np.dot(x, y))
        if score > best:
            best, at = score, shift
    return at * 72 / dpi


def diff_picture(a, b, path):
    ia, ib = np.asarray(a) > 0, np.asarray(b) > 0
    out = np.full((*ia.shape, 3), 255, np.uint8)
    out[ia & ~ib] = (220, 30, 30)
    out[ib & ~ia] = (30, 60, 220)
    out[ia & ib] = (0, 0, 0)
    Image.fromarray(out).save(path)


def fields_of(path):
    """Fields as {name: (page, [x0, y0, x1, y1])} in points from the top left of their page."""
    said = json.loads(Path(path).read_text())
    return {field['name']: (field['page'], field['rect']) for field in said.get('fields', [])}


def field_scores(original, result):
    out = []
    for name, (page, rect) in original.items():
        if name not in result:
            out.append({'name': name, 'page': page, 'found': False})
            continue
        got_page, got = result[name]
        centre = lambda r: ((r[0] + r[2]) / 2, (r[1] + r[3]) / 2)
        (cx, cy), (gx, gy) = centre(rect), centre(got)
        out.append({'name': name, 'page': page, 'found': True, 'same_page': got_page == page,
                    'offset_pt': round(((cx - gx) ** 2 + (cy - gy) ** 2) ** 0.5, 2),
                    'size_pt': [round(got[2] - got[0] - rect[2] + rect[0], 2), round(got[3] - got[1] - rect[3] + rect[1], 2)]})
    return out


def badness(page):
    """One number to rank pages by: lost and misordered words weigh most, then ink that does not meet."""
    return round(0.35 * page['missing'] + 0.25 * (1 - page['order']) + 0.25 * (1 - page['ink_f']) + 0.1 * min(1.0, abs(page['drift_pt']) / 36)
                 + 0.05 * min(1.0, page['reversed_lines'] / 3), 4)


def measure(original, result, into, dpi=DPI, fields=None, name=None):
    into = Path(into)
    into.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=into) as tmp:
        tmp = Path(tmp)
        ref_pics, out_pics = pictures(original, dpi, tmp, 'a'), pictures(result, dpi, tmp, 'b')
        ref_lines, out_lines = lines_of(original), lines_of(result)
        pages, masks = [], {}
        for number in range(1, max(len(ref_pics), len(out_pics)) + 1):
            if number > len(ref_pics) or number > len(out_pics):
                pages.append({'page': number, 'only_in': 'original' if number <= len(ref_pics) else 'result', 'ink_f': 0.0, 'recall': 0.0,
                              'precision': 0.0, 'drift_pt': 0.0, 'missing': 1.0 if number <= len(ref_pics) else 0.0, 'extra': 1.0 if number > len(ref_pics) else 0.0,
                              'order': 0.0, 'reversed_lines': 0, 'words': 0})
                pages[-1]['bad'] = badness(pages[-1])
                continue
            a = ink(ref_pics[number - 1])
            b = ink(out_pics[number - 1], a.size)
            recall, precision, f = ink_scores(a, b)
            ref_words = read_order(ref_lines[number - 1]) if number <= len(ref_lines) else []
            out_words = read_order(out_lines[number - 1]) if number <= len(out_lines) else []
            ref_count, out_count = Counter(ref_words), Counter(out_words)
            missing = sum((ref_count - out_count).values())
            extra = sum((out_count - ref_count).values())
            matcher = difflib.SequenceMatcher(None, ref_words, out_words, autojunk=False)
            common = sum(block.size for block in matcher.get_matching_blocks())
            page = {'page': number, 'ink_f': round(f, 4), 'recall': round(recall, 4), 'precision': round(precision, 4),
                    'drift_pt': round(drift(a, b, dpi), 1), 'words': len(ref_words),
                    'missing': round(missing / len(ref_words), 4) if ref_words else 0.0,
                    'extra': round(extra / max(1, len(out_words)), 4) if out_words else 0.0,
                    'missing_words': sorted((ref_count - out_count).elements())[:12],
                    'order': round(common / len(ref_words), 4) if ref_words else 1.0,
                    'reversed_lines': reversed_lines(ref_words, out_lines[number - 1]) if number <= len(out_lines) else 0}
            page['bad'] = badness(page)
            pages.append(page)
            masks[number] = (a, b)
        ranked = sorted(pages, key=lambda page: -page['bad'])
        for page in ranked[:3]:
            if page['page'] in masks:
                diff_picture(*masks[page['page']], into / f'worst-page-{page["page"]}.png')
    all_ref = Counter(word for lines in ref_lines for word in read_order([line for line in lines]))
    all_out = Counter(word for lines in out_lines for word in read_order([line for line in lines]))
    lost = all_ref - all_out
    letters = lambda words: Counter(letter for word, times in words.items() for letter in word * times)
    letters_lost = letters(all_ref) - letters(all_out)
    keys = ['bad', 'ink_f', 'missing', 'order', 'drift_pt', 'reversed_lines']
    mean = {key: round(sum(page[key] for page in pages) / len(pages), 4) for key in keys} if pages else {}
    report = {'name': name or Path(result).stem, 'dpi': dpi, 'radius': RADIUS, 'pages': {'original': len(ref_pics), 'result': len(out_pics)},
              'words': {'original': sum(all_ref.values()), 'result': sum(all_out.values()), 'lost': sum(lost.values()),
                        'lost_share': round(sum(lost.values()) / max(1, sum(all_ref.values())), 4), 'lost_sample': sorted(lost.elements())[:20],
                        'letters': sum(letters(all_ref).values()), 'letters_lost': sum(letters_lost.values()), 'letters_lost_sample': ''.join(sorted(letters_lost.elements()))[:40]},
              'mean': mean, 'worst': ranked[:5], 'max_drift_pt': max((abs(page['drift_pt']) for page in pages), default=0),
              'reversed_lines': sum(page['reversed_lines'] for page in pages), 'per_page': pages}
    if fields:
        report['fields'] = field_scores(fields_of(fields[0]), fields_of(fields[1]))
    (into / 'report.json').write_text(json.dumps(report, ensure_ascii=False, indent=1))
    (into / 'report.txt').write_text(summary(report))
    return report


def summary(report):
    worst = report['worst'][0] if report['worst'] else {}
    m = report['mean']
    lines = [f"{report['name']}: pages {report['pages']['original']} -> {report['pages']['result']}; letters lost {report['words']['letters_lost']}/{report['words']['letters']};"
             f" words lost {report['words']['lost']}/{report['words']['original']} ({report['words']['lost_share']:.2%}); reversed lines {report['reversed_lines']}; most drift {report['max_drift_pt']} pt",
             f"  mean  bad {m.get('bad', 0):.3f}  ink F {m.get('ink_f', 0):.3f}  missing {m.get('missing', 0):.3f}  order {m.get('order', 0):.3f}  drift {m.get('drift_pt', 0):+.1f} pt"]
    for page in report['worst'][:3]:
        lines.append(f"  worst p{page['page']:<3} bad {page['bad']:.3f}  ink F {page['ink_f']:.3f}  missing {page['missing']:.3f}  order {page['order']:.3f}"
                     f"  drift {page['drift_pt']:+.1f} pt  reversed {page['reversed_lines']}" + (f"  only in {page['only_in']}" if 'only_in' in page else ''))
    for field in report.get('fields', []):
        lines.append(f"  field {field['name']} p{field['page']}: " + ('not found' if not field['found'] else
                     f"{'same page' if field['same_page'] else 'OTHER PAGE'}, centre off by {field['offset_pt']} pt, size off by {field['size_pt']} pt"))
    return '\n'.join(lines) + '\n'


if __name__ == '__main__':
    args = sys.argv[1:]
    options = {}
    if '--dpi' in args:
        at = args.index('--dpi')
        options['dpi'] = int(args[at + 1])
        del args[at:at + 2]
    if '--fields' in args:
        at = args.index('--fields')
        options['fields'] = (args[at + 1], args[at + 2])
        del args[at:at + 3]
    if '--name' in args:
        at = args.index('--name')
        options['name'] = args[at + 1]
        del args[at:at + 2]
    if len(args) != 3:
        raise SystemExit(__doc__)
    print(summary(measure(*args, **options)), end='')
