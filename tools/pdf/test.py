"""Check the PDF the contract example writes, with tools from outside: qpdf, pdftotext, pdftoppm.
Usage: test.py contract.pdf [directory for pictures]"""
import re, subprocess, sys, tempfile, os
from PIL import Image

pdf = sys.argv[1]
shots = sys.argv[2] if len(sys.argv) > 2 else tempfile.mkdtemp()
checks = 0


def check(what, ok, got=None):
    global checks
    checks += 1
    if not ok:
        raise SystemExit(f'FAILED: {what}: {got!r}')


def run(*args):
    return subprocess.run(args, capture_output=True, text=True)


sound = run('qpdf', '--check', pdf)
check('the file is a sound PDF', sound.returncode == 0 and 'No syntax or stream encoding errors' in sound.stdout, sound.stdout + sound.stderr)
pages = int(run('qpdf', '--show-npages', pdf).stdout.strip())
check('it has several pages', pages >= 3, pages)
text = run('pdftotext', pdf, '-').stdout
# Readers of PDF files put spaces where they see gaps and wrap runs in direction marks: what is checked
# is the letters and their order.
MARKS = [0x202A, 0x202B, 0x202C, 0x200E, 0x200F]
plain = ''.join(c for c in text if ord(c) not in MARKS and not c.isspace())


def has(words):
    return ''.join(words.split()) in plain


check('the title can be read', has('عقد تقديم خدمات'), plain[:200])
check('Arabic words come out whole and in order', has('يلتزم الطرف الثاني') and has('تاريخ النفاذ'), plain[:400])
check('Latin words inside Arabic text come out', has('Second Party') and has('12,500'))
words = ''.join(' ' if ord(c) in MARKS else c for c in text).split()
check('a word whose letters the font kerns apart is still read as one word', 'ريال' in words and 'ويتفق' in words, [w for w in words if 'يال' in w or 'يتفق' in w][:6])
check('the numbers of the clauses are there', has('1.1') and has('البند الأول'))
check('the cells of the table are there', has('First Party') and has('الطرف الأول'))
for number in range(1, pages + 1):
    check(f'page {number} says which page it is', has(f'صفحة {number} من {pages}'), plain[-300:])
check('underlined Latin text is there', has('Signed in Riyadh'))
first = ''.join(run('pdftotext', '-f', '1', '-l', '1', pdf, '-').stdout.split())
check('the note stands at the foot of the first page, under its text', 'Approvedbybothparties.' in first and first.index('Approvedbybothparties.') > first.index('SecondParty'), first[-300:])

layout = run('pdftotext', '-bbox', pdf, '-').stdout
most = 0
for sheet in layout.split('<page ')[1:]:
    tops = [float(top) for top in re.findall(r'yMin="([\d.]+)"[^>]*>12,500<', sheet)]
    gaps = [b - a for a, b in zip(tops, tops[1:])]
    if len(gaps) >= 2:
        most = max([most] + [gap - min(gaps) for gap in gaps if gap - min(gaps) < 80])
check('the text of the clause under the floating picture starts under it, not beside it', most >= 45, most)

# The first page as a picture: ink where the text is, the red of the picture, the lines of the table.
subprocess.run(['pdftoppm', '-r', '72', '-f', '1', '-l', '1', '-png', pdf, os.path.join(shots, 'pdf')], check=True)
name = [f for f in sorted(os.listdir(shots)) if f.startswith('pdf-') and f.endswith('.png')][0]
page = Image.open(os.path.join(shots, name)).convert('RGB')
check('the page is A4', abs(page.width - 595) <= 1 and abs(page.height - 842) <= 1, page.size)
pixels = page.load()
dark = red = blue = green = 0
longest = 0
left, red_left, red_top = page.width, page.width, page.height
for y in range(page.height):
    run_length = 0
    for x in range(page.width):
        r, g, b = pixels[x, y]
        if r < 100 and g < 100 and b < 100:
            dark += 1
        # The lines of a table are light grey.
        if max(r, g, b) < 245 and max(r, g, b) - min(r, g, b) < 14:
            run_length += 1
            longest = max(longest, run_length)
        else:
            run_length = 0
        if r > 150 and g < 90 and b < 90:
            red += 1
            red_left, red_top = min(red_left, x), min(red_top, y)
        if b > 150 and r < 110:
            blue += 1
        if g > 120 and r < 90 and b < 110:
            green += 1
        if r < 200 or g < 200 or b < 200:
            left = min(left, x)
check('there is text on the page', dark > 5000, dark)
# The title is the first thing on the page and is set larger: its ink is taller than a line of text.
rows = [y for y in range(page.height) if any(pixels[x, y][0] < 120 for x in range(page.width))]
tall = next(n for n, y in enumerate(rows) if n + 1 == len(rows) or rows[n + 1] != y + 1) + 1
check('the title is drawn at its own size', tall >= 13, tall)
check('the picture is drawn at its size', 1500 < red < 2100, red)
check('the picture stands in the text, not at the corner of the sheet', red_left > 150 and red_top > 250, (red_left, red_top))
check('the link is drawn in blue', blue > 40, blue)
check('the word with a colour of its own is drawn in it', green > 30, green)
check('nothing is drawn in the left margin', left >= 70, left)
check('the lines of the table cross the text area', longest > 400, longest)
margin = sum(1 for y in range(0, 60) for x in range(page.width) if pixels[x, y][0] < 200)
check('the top margin is empty', margin == 0, margin)
foot = sum(1 for y in range(page.height - 72, page.height) for x in range(page.width) if pixels[x, y][0] < 200)
check('the line at the foot is in the bottom margin', foot > 30, foot)
# What the file keeps besides what it draws: the link can be clicked where its words stand, and the
# title is listed beside the pages.
import json
leads = [line.split() for line in run('pdfinfo', '-url', pdf).stdout.splitlines()[1:]]
check('the text that leads somewhere can be clicked', leads == [['1', 'Annotation', 'https://example.com/terms']], leads)
inside = json.loads(run('qpdf', '--json', pdf).stdout)
boxes = [value['value'] for objects in inside['qpdf'][1:] for value in objects.values() if isinstance(value.get('value'), dict) and value['value'].get('/Subtype') == '/Link']
box = boxes[0]['/Rect'] if boxes else None
check('where it is clicked is where its words are drawn: as tall as its line, a few words wide, at the left margin, in the lower half of the page', box is not None and 5 < box[3] - box[1] < 45 and 40 < box[2] - box[0] < 200 and 60 < box[0] < 90 and 400 < box[1] < 700, box)
listed = inside.get('outlines', [])
check('the title is listed beside the pages, and leads to its place at the top of the first', len(listed) == 1 and listed[0]['title'] == 'عقد تقديم خدمات' and listed[0]['destpageposfrom1'] == 1 and listed[0]['dest'][1] == '/XYZ' and 700 < listed[0]['dest'][3] < 800, listed)
named = [line.split(':', 1)[1].strip() for line in run('pdfinfo', pdf).stdout.splitlines() if line.startswith('Title:')]
check('the file is called what its first title says', named == ['عقد تقديم خدمات'], named)
print(f'pdf-test: {checks} checks passed on {pages} pages')
