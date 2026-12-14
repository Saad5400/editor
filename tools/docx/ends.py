"""Check the heads and feet of the document `--example ends` writes: each section's own or the one
before it, even pages theirs, the third section's first page its own. Read in the Word file, and
on every page of the editor's PDF and of the Word file as LibreOffice prints it.
Usage: ends.py ends.pdf ends.docx"""
import os, subprocess, sys, tempfile, zipfile
import xml.etree.ElementTree as ET

pdf, docx = sys.argv[1], sys.argv[2]
W = '{http://schemas.openxmlformats.org/wordprocessingml/2006/main}'
R = '{http://schemas.openxmlformats.org/officeDocument/2006/relationships}'
checks = 0


def check(what, ok, got=None):
    global checks
    checks += 1
    if not ok:
        raise SystemExit(f'FAILED: {what}: {got!r}')


box = zipfile.ZipFile(docx)
settings = ET.fromstring(box.read('word/settings.xml'))
check('the file says even pages have heads and feet of their own', settings.find(f'{W}evenAndOddHeaders') is not None)
body = ET.fromstring(box.read('word/document.xml')).find(f'{W}body')
sections = list(body.iter(f'{W}sectPr'))
check('it has three sections', len(sections) == 3, len(sections))
named = [{(ref.tag.split('}')[1], ref.get(f'{W}type')): ref.get(f'{R}id') for ref in section if ref.tag.endswith('Reference')} for section in sections]
head = lambda at, kind: named[at].get(('headerReference', kind))
check('every section names its heads and feet, so that Word gives none the one before it', all(head(at, 'default') and head(at, 'even') for at in range(3)), named)
check('the second has a head of its own, which the third names again', head(1, 'default') != head(0, 'default') and head(2, 'default') == head(1, 'default'), named)
check('even pages are the document\'s in every section', head(0, 'even') == head(1, 'even') == head(2, 'even'), named)
check('only the third section has a title page', [section.find(f'{W}titlePg') is not None for section in sections] == [False, False, True] and head(2, 'first'), named)


def ends(printed):
    """What each page says: its section, and the words at its head and foot."""
    count = int(next(line.split()[1] for line in subprocess.run(['pdfinfo', printed], capture_output=True, text=True).stdout.splitlines() if line.startswith('Pages:')))
    pages = []
    for page in range(1, count + 1):
        words = subprocess.run(['pdftotext', '-f', str(page), '-l', str(page), printed, '-'], capture_output=True, text=True).stdout.split()
        section = next((word for word in words if word.startswith('Section')), None)
        heads = [word for word in words if word.startswith('Head')]
        feet = [f'{word} {after}' for word, after in zip(words, words[1:]) if word.startswith('Foot')]
        pages.append((section, heads, feet))
    return pages


def expect(pages, who):
    check(f'{who}: the sections fill pages, in order', [p[0] for p in pages] == sorted(p[0] for p in pages) and {p[0] for p in pages} == {'SectionA', 'SectionB', 'SectionC'}, pages)
    for number, (section, heads, feet) in enumerate(pages, 1):
        first = pages[number - 2][0] != section if number > 1 else True
        even = number % 2 == 0
        if section == 'SectionC' and first:
            want = (['HeadCover'], [f'FootOdd {number}'])
        elif even:
            want = (['HeadEven'], [f'FootEven {number}'])
        else:
            want = (['HeadOdd' if section == 'SectionA' else 'HeadSecond'], [f'FootOdd {number}'])
        check(f'{who}: page {number} of {section} shows its own ends', (heads, feet) == want, (heads, feet, want))
    return len(pages)


ours = expect(ends(pdf), 'the editor\'s PDF')
office = next((name for name in ['soffice', 'libreoffice'] if subprocess.run(['which', name], capture_output=True).returncode == 0), None)
if office is None:
    print(f'docx-test ends: {checks} checks passed on {ours} pages; LibreOffice is not here')
    raise SystemExit(0)
out = tempfile.mkdtemp()
made = subprocess.run([office, '--headless', f'-env:UserInstallation=file://{out}/profile', '--convert-to', 'pdf', '--outdir', out, docx], capture_output=True, text=True, timeout=180)
printed = os.path.join(out, os.path.splitext(os.path.basename(docx))[0] + '.pdf')
check('LibreOffice opens the file and prints it', os.path.exists(printed), made.stdout + made.stderr)
theirs = expect(ends(printed), 'LibreOffice')
print(f'docx-test ends: {checks} checks passed, the editor on {ours} pages and LibreOffice on {theirs}')
