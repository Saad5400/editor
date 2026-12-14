"""Check the Word file the contract example writes, with tools from outside: Python's own reader of
zip files and XML, and LibreOffice, which opens the file as Word would and prints it.
Usage: test.py contract.docx"""
import os, subprocess, sys, tempfile, zipfile
import xml.etree.ElementTree as ET

docx = sys.argv[1]
checks = 0
W = '{http://schemas.openxmlformats.org/wordprocessingml/2006/main}'
R = '{http://schemas.openxmlformats.org/officeDocument/2006/relationships}'
A = '{http://schemas.openxmlformats.org/drawingml/2006/main}'


def check(what, ok, got=None):
    global checks
    checks += 1
    if not ok:
        raise SystemExit(f'FAILED: {what}: {got!r}')


box = zipfile.ZipFile(docx)
check('the file is a sound zip file', box.testzip() is None)
names = box.namelist()
check('the kinds of its parts are said first', names[0] == '[Content_Types].xml', names)
parts = {name: ET.fromstring(box.read(name)) for name in names if name.endswith(('.xml', '.rels'))}
check('every part is well-formed XML', len(parts) >= 7, names)
for needed in ['_rels/.rels', 'word/document.xml', 'word/styles.xml', 'word/settings.xml', 'word/footer1.xml', 'word/_rels/document.xml.rels']:
    check(f'{needed} is in the file', needed in names, names)
kinds = box.read('[Content_Types].xml').decode()
for part in ['/word/document.xml', '/word/styles.xml', '/word/settings.xml', '/word/footer1.xml']:
    check(f'the kind of {part} is said', f'PartName="{part}"' in kinds, kinds)
links = {link.get('Id'): link.get('Target') for link in parts['word/_rels/document.xml.rels']}
check('every part the document links to is in the file', all(f'word/{target}' in names for target in links.values() if '://' not in target), links)

body = parts['word/document.xml'].find(f'{W}body')
paragraphs = body.findall(f'{W}p')


def text_of(node):
    return ''.join(t.text or '' for t in node.iter(f'{W}t'))


def has(node, path):
    return node.find(path) is not None


texts = [text_of(p) for p in paragraphs]
check('the title is the first paragraph, in the middle', texts[0] == 'عقد تقديم خدمات' and paragraphs[0].find(f'{W}pPr/{W}jc').get(f'{W}val') == 'center', texts[0])
check('it runs from the right', has(paragraphs[0], f'{W}pPr/{W}bidi') and all(has(r, f'{W}rPr/{W}rtl') for r in paragraphs[0].findall(f'{W}r')))
title_size = int(paragraphs[0].find(f'{W}r/{W}rPr/{W}sz').get(f'{W}val'))
clause_size = int(paragraphs[1].find(f'{W}r/{W}rPr/{W}sz').get(f'{W}val'))
check('a heading is larger than the text and bold', title_size > clause_size and has(paragraphs[0], f'{W}r/{W}rPr/{W}b'), (title_size, clause_size))
check("the title is one of Word's own titles of the first level", paragraphs[0].find(f'{W}pPr/{W}pStyle').get(f'{W}val') == 'Heading1' and not has(paragraphs[1], f'{W}pPr/{W}pStyle'))
levels = {style.get(f'{W}styleId'): style.find(f'{W}pPr/{W}outlineLvl').get(f'{W}val') for style in parts['word/styles.xml'].findall(f'{W}style') if style.get(f'{W}styleId', '').startswith('Heading')}
check('each of those titles says its level in the outline', levels.get('Heading1') == '0' and levels.get('Heading6') == '5' and len(levels) == 9, levels)
clause = paragraphs[1]
check('a clause is whole and justified', texts[1].startswith('يلتزم الطرف الثاني (Second Party) بسداد مبلغ 12,500 ريال') and clause.find(f'{W}pPr/{W}jc').get(f'{W}val') == 'both', texts[1])
ways = [(text_of(r), has(r, f'{W}rPr/{W}rtl')) for r in clause.findall(f'{W}r')]
check('Latin words inside Arabic text are runs from the left', ('Second Party', False) in ways, ways)
check('digits go on with the Arabic before them', any(way and '12,500' in text for text, way in ways), ways)
item = next(p for p in paragraphs if 'البند الأول' in text_of(p) and 'فرع' not in text_of(p))
check('an item of levelled numbers is one of Word\'s, its number not written', not text_of(item).startswith('1.') and item.find(f'{W}pPr/{W}numPr') is not None and item.find(f'{W}pPr/{W}ind').get(f'{W}hanging') is not None, text_of(item))
sub = next(p for p in paragraphs if 'فرع من البند الأول' in text_of(p))
indent = lambda p: int(p.find(f'{W}pPr/{W}ind').get(f'{W}left'))
check('an item one level down is of the same list a level down and further in', not text_of(sub).startswith('1.1') and indent(sub) > indent(item), (text_of(sub), indent(sub), indent(item)))
signed = next(p for p in paragraphs if 'Signed in Riyadh' in text_of(p))
check('a paragraph said to run from the left does', not has(signed, f'{W}pPr/{W}bidi'))
followed = signed.find(f'{W}hyperlink')
link = next(r for r in followed.findall(f'{W}r') if 'Signed' in text_of(r))
check('a link is underlined and in its colour', has(link, f'{W}rPr/{W}u') and link.find(f'{W}rPr/{W}color').get(f'{W}val') != '000000')
check('a link leads where it says, outside the file', links.get(followed.get(f'{R}id')) == 'https://example.com/terms' and 'TargetMode="External"' in box.read('word/_rels/document.xml.rels').decode(), links)
check('the text after a link leads nowhere', 'approved' not in text_of(followed))
coloured = next(r for r in signed.findall(f'{W}r') if 'approved' in text_of(r))
check('a word keeps its colour', coloured.find(f'{W}rPr/{W}color').get(f'{W}val') == '00A030')
blip = signed.find(f'.//{A}blip')
check('a picture stands in its line', blip is not None and has(signed, f'{W}r/{W}drawing'))
check('a note at the foot of the page is Word\'s own footnote', has(clause, f'{W}r/{W}footnoteReference') and 'Approved by both parties.' not in ''.join(texts), texts[-3:])
footnotes = parts.get('word/footnotes.xml')
noted = [text_of(note) for note in footnotes.findall(f'{W}footnote') if note.get(f'{W}type') is None] if footnotes is not None else []
check('its words are in the part of footnotes, after the number Word counts', noted == [' Approved by both parties.'] and has(footnotes, f'.//{W}footnoteRef'), noted)
picture = links.get(blip.get(f'{R}embed'))
check('the picture is in the file, as the file it was', picture and box.read(f'word/{picture}').startswith(b'\x89PNG'), picture)
extent = signed.find('.//{http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing}extent')
check('it is as large as the document says: 60 by 30 points', (extent.get('cx'), extent.get('cy')) == ('762000', '381000'), extent.attrib)
WP = '{http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing}'
anchors = [p.find(f'.//{WP}anchor') for p in paragraphs if p.find(f'.//{WP}anchor') is not None]
check('a picture floats from its paragraph, the text only above and under it', len(anchors) == 1 and has(anchors[0], f'{WP}wrapTopAndBottom') and anchors[0].find(f'{WP}positionV').get('relativeFrom') == 'paragraph', [list(a) for a in anchors])

tables = body.findall(f'{W}tbl')
check('there is one table', len(tables) == 1, len(tables))
rows = tables[0].findall(f'{W}tr')
cells = [[text_of(c) for c in row.findall(f'{W}tc')] for row in rows]
check('its cells hold their text, row by row', cells == [['الطرف الأول', 'الطرف الثاني'], ['First Party', 'Second Party'], ['', '']], cells)
check('on a sheet that starts at the right its first column is at the right', has(tables[0], f'{W}tblPr/{W}bidiVisual'))
grid = [int(col.get(f'{W}w')) for col in tables[0].findall(f'{W}tblGrid/{W}gridCol')]
check('its columns share the room between the margins', len(grid) == 2 and abs(sum(grid) - (595 - 144) * 20) <= 4, grid)
check('it is drawn with all its lines', len(tables[0].find(f'{W}tblPr/{W}tblBorders')) == 6)

section = body.find(f'{W}sectPr')
size, margins = section.find(f'{W}pgSz'), section.find(f'{W}pgMar')
check('the sheet is A4 with margins of an inch', (size.get(f'{W}w'), size.get(f'{W}h')) == ('11900', '16840') and margins.get(f'{W}top') == '1440' and margins.get(f'{W}left') == '1440', (size.attrib, margins.attrib))
check('the sheet starts at the right', has(section, f'{W}bidi'))
check('the pages have a foot', links.get(section.find(f'{W}footerReference').get(f'{R}id')) == 'footer1.xml')
foot = parts['word/footer1.xml']
asked = [i.text.strip() for i in foot.iter(f'{W}instrText')]
check("the foot counts the page's number and the pages", asked == ['PAGE', 'NUMPAGES'] and 'صفحة' in text_of(foot) and '{page' not in text_of(foot), (asked, text_of(foot)))

# Items of lists are Word's own lists: each says which list and how deep, their numbers are not
# written out, and a part of the file says how each list counts.
listed = [(text_of(p), p.find(f'{W}pPr/{W}numPr')) for p in paragraphs if p.find(f'{W}pPr/{W}numPr') is not None]
said = [(text, numbered.find(f'{W}numId').get(f'{W}val'), numbered.find(f'{W}ilvl').get(f'{W}val')) for text, numbered in listed]
check('items of lists say which list of the file they are of, and how deep', said == [('البند الأول', '1', '0'), ('فرع من البند الأول', '1', '1'), ('counted one', '2', '0'), ('counted two', '2', '0'), ('lettered', '3', '1')], said)
numbering = parts['word/numbering.xml']
formats = [shape.find(f'{W}lvl/{W}numFmt').get(f'{W}val') for shape in numbering.iter(f'{W}abstractNum')]
check('a part says what each list counts with', formats == ['decimal', 'decimal', 'lowerLetter'] and len(list(numbering.iter(f'{W}num'))) == 3, formats)

def pushed(pdf):
    """Whether a clause on some page starts a picture's height further down than the others."""
    import re
    layout = subprocess.run(['pdftotext', '-bbox', pdf, '-'], capture_output=True, text=True).stdout
    most = 0
    for page in layout.split('<page ')[1:]:
        tops = [float(top) for top in re.findall(r'yMin="([\d.]+)"[^>]*>12,500<', page)]
        gaps = [b - a for a, b in zip(tops, tops[1:])]
        if len(gaps) >= 2:
            most = max([most] + [gap - min(gaps) for gap in gaps if gap - min(gaps) < 80])
    return most >= 45


office = next((name for name in ['soffice', 'libreoffice'] if subprocess.run(['which', name], capture_output=True).returncode == 0), None)
if office is None:
    print(f'docx-test: {checks} checks passed; LibreOffice is not here, so the file was not opened as Word would')
    raise SystemExit(0)
out = tempfile.mkdtemp()
made = subprocess.run([office, '--headless', f'-env:UserInstallation=file://{out}/profile', '--convert-to', 'pdf', '--outdir', out, docx], capture_output=True, text=True, timeout=180)
pdf = os.path.join(out, os.path.splitext(os.path.basename(docx))[0] + '.pdf')
check('LibreOffice opens the file and prints it', os.path.exists(pdf), made.stdout + made.stderr)
info = subprocess.run(['pdfinfo', pdf], capture_output=True, text=True).stdout
pages = int(next(line.split()[1] for line in info.splitlines() if line.startswith('Pages:')))
check('it prints on more than one A4 page', pages >= 2 and 'A4' in info, info)
words = subprocess.run(['pdftotext', pdf, '-'], capture_output=True, text=True).stdout
MARKS = [0x202A, 0x202B, 0x202C, 0x200E, 0x200F]
plain = ''.join(c for c in words if ord(c) not in MARKS and not c.isspace())
for said in ['Second Party', '12,500', 'Signed in Riyadh', 'approved', 'First Party', '1.1', '2.counted one', '3.counted two', 'a.lettered']:
    check(f'{said!r} is printed', ''.join(said.split()) in plain, plain[:300])
first = ''.join(subprocess.run(['pdftotext', '-f', '1', '-l', '1', pdf, '-'], capture_output=True, text=True).stdout.split())
check('the footnote is printed on the first page, under its text', 'Approvedbybothparties.' in first and first.index('Approvedbybothparties.') > first.index('SecondParty'), first[-300:])
check('the text of the clause under the floating picture starts under it, not beside it', pushed(pdf))
last = subprocess.run(['pdftotext', '-f', str(pages), '-l', str(pages), pdf, '-'], capture_output=True, text=True).stdout
check('the foot of the last page says its number and how many there are', str(pages) in ''.join(c for c in last if c.isdigit() or c == ' ').split(), last[-200:])
print(f'docx-test: {checks} checks passed, the file opened and printed by LibreOffice on {pages} pages')
