"""Measure import and export against the originals, on whole sets of files. Usage, from the repository's root:

  uv run --with pillow --with numpy --with pikepdf --with pyhanko --with playwright==1.63.0 \\
      python3 tools/fidelity/run.py <set> <work directory> [files…] [--fonts dir] [--cli path] [--limit n]

Sets:
  booklet   the synthetic 45-page booklet (booklet.py), made once in the work directory, then
            kept:    its PDF as a contract kept as PDF pages, its fields over them, printed by editor-cli;
            word:    its Word source read as an editable draft in the browser (shell/docx.js), printed;
            export:  that draft written as a Word file and printed by LibreOffice, against the editor's own PDF;
            reflow:  a paragraph on its tenth page made longer: what moved on the pages after it.
  word      Word files (the arguments, or tools/web/word_files.py's when none): each printed by LibreOffice, against
            the same file read in the browser and printed by editor-cli; and its export round trip.
  roundtrip the old editor's JSON, one document a line (a file argument): each printed by editor-cli as PDF, against
            its Word file printed by LibreOffice; and a paragraph made longer, as for the booklet.

Each comparison writes a folder with measure.py's report; a summary of all is printed and written to summary.txt.
Needs editor-cli built (`cargo build --release -p ed-bind-cli --features clm`), the browser build (`cargo xtask web`)
for the sets that read Word files, LibreOffice, Poppler and qpdf.
"""
import base64, functools, http.server, json, os, re, shutil, subprocess, sys, tempfile, threading
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent.parent
sys.path[:0] = [str(HERE), str(ROOT / 'tools' / 'web')]
import measure, booklet  # noqa: E402

EXTRA = ' Every clause of this booklet is read with the others and none is waived by silence. ' * 3


def option(args, name, default):
    if name in args:
        at = args.index(name)
        value = args[at + 1]
        del args[at:at + 2]
        return value
    return default


class Cli:
    def __init__(self, path, fonts):
        self.path, self.fonts = str(path), str(fonts)

    def __call__(self, *args, data=b''):
        done = subprocess.run([self.path, '--profile', 'clm', *args, '--fonts', self.fonts], input=data, capture_output=True, timeout=600)
        if done.returncode != 0:
            raise RuntimeError(f'editor-cli {" ".join(args)} exited {done.returncode}: {done.stderr.decode()[:300]}')
        return done.stdout

    def import_json(self, old, want='places,blocks'):
        return json.loads(self('import', '--want', want, data=json.dumps(old).encode()))

    def read(self, snapshot, want):
        return json.loads(self('read', '--want', want, data=base64.b64decode(snapshot)))

    def print(self, snapshot, kind, pictures=None):
        return self('print', kind, data=json.dumps({'snapshot': snapshot, 'pictures': pictures or {}, 'clean': True}).encode())

    def write_block(self, snapshot, block, text):
        said = {'snapshot': snapshot, 'command': 'write-block', 'args': {'ref': block, 'text': text}}
        return base64.b64encode(self('run', data=json.dumps(said).encode())).decode()


class Browser:
    """The editor's own page in Chromium, reading Word files as an application's page does (`bringWord`)."""

    def __enter__(self):
        from playwright.sync_api import sync_playwright
        handler = functools.partial(type('Quiet', (http.server.SimpleHTTPRequestHandler,), {'log_message': lambda *_: None}), directory=str(ROOT))
        self.server = http.server.ThreadingHTTPServer(('127.0.0.1', 0), handler)
        threading.Thread(target=self.server.serve_forever, daemon=True).start()
        self.play = sync_playwright().start()
        self.browser = self.play.chromium.launch()
        self.url = f'http://127.0.0.1:{self.server.server_address[1]}/shell/index.html'
        return self

    def __exit__(self, *_):
        self.browser.close()
        self.play.stop()
        self.server.shutdown()

    def read_word(self, data):
        page = self.browser.new_page(viewport={'width': 900, 'height': 1200})
        faults = []
        page.on('pageerror', lambda error: faults.append(str(error)))
        try:
            page.goto(self.url)
            page.wait_for_function('window.editor !== undefined', timeout=60000)
            said = page.evaluate("""async (packed) => {
                const view = window.editor;
                const left = [];
                const done = await view.bringWord(Uint8Array.from(atob(packed), (c) => c.charCodeAt(0)), { sheet: true, left });
                const bytes = view.snapshot();
                let text = '';
                for (let at = 0; at < bytes.length; at += 0x8000) text += String.fromCharCode(...bytes.subarray(at, at + 0x8000));
                return { done, left, snapshot: btoa(text) };
            }""", base64.b64encode(data).decode())
        finally:
            page.close()
        if said['done'] is False or faults:
            raise RuntimeError(f'the browser did not read the Word file: {faults[:2]}')
        return said['snapshot'], said['left']


def office(docx, pdf, fonts):
    booklet.office_pdf(docx, pdf, fonts)


def placed_fields(places):
    """Fields as measure.py takes them, from what editor-cli says of where they stand."""
    return {'fields': [{'name': field['id'], 'page': field['page'] + 1, 'rect': [field['x'], field['y'], field['x'] + field['width'], field['y'] + field['height']]}
                       for field in places.get('fields', [])]}


def kept_json(pdf, fields):
    """The contract a kept PDF is to the editor, as CLM hands it over: a picture a page, its fields at shares of them."""
    sizes = [[float(v) for v in size] for size in re.findall(r'Page\s+\d+ size:\s+([\d.]+) x ([\d.]+)', subprocess.run(['pdfinfo', '-f', '1', '-l', '9999', str(pdf)], capture_output=True, text=True).stdout)]
    sheets = [{'width': w, 'height': h, 'rotation': 0} for w, h in sizes]
    variables = []
    for field in fields:
        w, h = sizes[field['page'] - 1]
        x0, y0, x1, y1 = field['rect']
        variables.append({'id': field['name'], 'type': field['kind'], 'label': field['name'],
                          'settings': {'page': field['page'], 'relativeXPct': x0 / w, 'relativeYPct': y0 / h, 'widthPct': (x1 - x0) / w, 'heightPct': (y1 - y0) / h}})
    return {'type': 'doc', 'attrs': {'pdfSheet': {'width': sizes[0][0], 'height': sizes[0][1]}, 'pdfSheets': sheets, 'blockVariables': variables},
            'content': [{'type': 'pdfPage', 'attrs': {'number': n}} for n in range(1, len(sizes) + 1)]}


def page_pictures(pdf, into, dpi=150):
    """The pictures of a PDF's pages as CLM makes them for the editor: PNG at 150 dots per inch."""
    subprocess.run(['pdftoppm', '-r', str(dpi), '-png', str(pdf), str(into / 'page')], check=True)
    shots = sorted(into.glob('page-*.png'), key=lambda path: int(path.stem.rsplit('-', 1)[1]))
    return {f'/pdf-page/{n}': base64.b64encode(path.read_bytes()).decode() for n, path in enumerate(shots, 1)}


def reflow(cli, snapshot, into, page_at=None):
    """A paragraph made longer, and what that did to the pages after it: those before unchanged, nothing lost, the
    rest in order, each later page's words those of the page before the edit pushed down."""
    before = cli.print(snapshot, 'pdf')
    blocks = cli.read(snapshot, 'blocks')['blocks']
    places = cli.read(snapshot, 'places')
    (into / 'before.pdf').write_bytes(before)
    pages = len(measure.lines_of(into / 'before.pdf'))
    target = page_at or max(1, pages // 4)
    # The first long block whose first words stand in a row on that page.
    page_words = measure.read_order(measure.lines_of(into / 'before.pdf')[target - 1])
    def on_page(block):
        head = measure.tokens(block['text'])[:6]
        return len(block['text']) > 80 and len(head) == 6 and any(page_words[at:at + 6] == head for at in range(len(page_words)))
    chosen = next((block for block in blocks if on_page(block)), None)
    if chosen is None:
        return {'skipped': 'no long paragraph on the page'}
    edited = cli.write_block(snapshot, chosen['id'], chosen['text'] + EXTRA)
    after = cli.print(edited, 'pdf')
    (into / 'after.pdf').write_bytes(after)
    a, b = measure.lines_of(into / 'before.pdf'), measure.lines_of(into / 'after.pdf')
    report = measure.measure(into / 'before.pdf', into / 'after.pdf', into / 'pages', name='reflow')
    unchanged = all(page['ink_f'] == 1.0 for page in report['per_page'][:target - 1])
    flat = lambda pages: [word for lines in pages for word in measure.read_order(lines)]
    added = [measure.canon(word) for word in EXTRA.split() if measure.canon(word)]
    from collections import Counter
    import difflib
    old, new = flat(a), flat(b)
    lost = Counter(old) - Counter(new)
    surplus = Counter(new) - Counter(old) - Counter(added)
    matcher = difflib.SequenceMatcher(None, old, new, autojunk=False)
    kept_order = sum(block.size for block in matcher.get_matching_blocks()) / max(1, len(old))
    # A later page's first words should be a run of the words before it pushed down, not a jump.
    moved = []
    for number in range(target + 1, min(len(a), len(b)) + 1):
        first = flat([b[number - 1]])[:6]
        start = len(flat(a[:number - 1]))
        found = [i for i in range(len(old) - len(first)) if old[i:i + len(first)] == first]
        moved.append(min((i - start for i in found), key=abs) if found else None)
    fields_before = {field['id']: field['page'] for field in places.get('fields', [])}
    fields_after = {field['id']: field['page'] for field in cli.read(edited, 'places').get('fields', [])}
    return {'edited_page': target, 'pages': [len(a), len(b)], 'pages_before_unchanged': unchanged, 'words_lost': sum(lost.values()),
            'words_surplus': sum(surplus.values()), 'order_kept': round(kept_order, 4), 'later_page_starts_moved_by_words': moved,
            'unanchored_page_starts': sum(m is None for m in moved),
            'fields_moved_pages': {name: [fields_before[name], fields_after.get(name)] for name in fields_before if fields_before[name] != fields_after.get(name)}}


def run_booklet(work, cli, fonts):
    made = work / 'booklet'
    if not (made / 'booklet.pdf').exists():
        booklet.build(made, fonts)
    original, plain = made / 'booklet.pdf', made / 'plain.pdf'
    fields = json.loads((made / 'fields.json').read_text())['fields']
    results = {}
    # Kept as PDF pages, its fields over them.
    kept = work / 'kept'
    kept.mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory(dir=work) as tmp:
        pictures = page_pictures(original, Path(tmp))
    said = cli.import_json(kept_json(original, fields), want='places')
    (kept / 'result.pdf').write_bytes(cli.print(said['snapshot'], 'pdf', pictures))
    (kept / 'fields.json').write_text(json.dumps(placed_fields(said['places'])))
    results['booklet kept as PDF'] = measure.measure(original, kept / 'result.pdf', kept, fields=(made / 'fields.json', kept / 'fields.json'), name='booklet kept as PDF')
    # Read from its Word source as an editable draft.
    word = work / 'word'
    word.mkdir(exist_ok=True)
    with Browser() as browser:
        snapshot, left = browser.read_word((made / 'booklet.docx').read_bytes())
    (word / 'left.json').write_text(json.dumps(left, ensure_ascii=False))
    (word / 'result.pdf').write_bytes(cli.print(snapshot, 'pdf'))
    results['booklet as editable draft'] = measure.measure(plain, word / 'result.pdf', word, name='booklet as editable draft')
    results['booklet as editable draft']['left_out'] = left
    results['booklet draft, Word export'] = export(cli, snapshot, work / 'export', fonts, 'booklet draft, Word export')
    (work / 'reflow').mkdir(exist_ok=True)
    results['booklet draft, reflow'] = reflow(cli, snapshot, work / 'reflow', page_at=10)
    return results


def export(cli, snapshot, into, fonts, name, pictures=None):
    """The editor's own PDF against its Word file printed by LibreOffice."""
    into.mkdir(parents=True, exist_ok=True)
    (into / 'editor.pdf').write_bytes(cli.print(snapshot, 'pdf', pictures))
    (into / 'export.docx').write_bytes(cli.print(snapshot, 'docx', pictures))
    office(into / 'export.docx', into / 'office.pdf', fonts)
    return measure.measure(into / 'editor.pdf', into / 'office.pdf', into, name=name)


def run_word(work, cli, fonts, files):
    results = {}
    if not files:
        import word_files
        files = []
        (work / 'files').mkdir(parents=True, exist_ok=True)
        for name, make in word_files.FILES.items():
            path = work / 'files' / f'{name}.docx'
            path.write_bytes(make())
            files.append(path)
    with Browser() as browser:
        for path in map(Path, files):
            into = work / re.sub(r'[^\w-]+', '-', path.stem)
            into.mkdir(parents=True, exist_ok=True)
            try:
                shutil.copy(path, into / 'original.docx')
                office(into / 'original.docx', into / 'original.pdf', fonts)
                snapshot, left = browser.read_word(path.read_bytes())
                (into / 'result.pdf').write_bytes(cli.print(snapshot, 'pdf'))
                results[path.name] = measure.measure(into / 'original.pdf', into / 'result.pdf', into / 'import', name=f'{path.name} import')
                results[path.name]['left_out'] = left
                results[path.name + ' export'] = export(cli, snapshot, into / 'export', fonts, f'{path.name} export')
            except Exception as error:  # noqa: BLE001
                results[path.name] = {'error': str(error)[:300]}
    return results


def run_roundtrip(work, cli, fonts, lines_file, limit):
    results = {}
    lines = Path(lines_file).read_text().splitlines()
    for number, line in enumerate(lines[:limit], 1):
        into = work / f'doc-{number}'
        try:
            old = json.loads(line)
            snapshot = cli.import_json(old, want='places')['snapshot']
            results[f'document {number} export'] = export(cli, snapshot, into, fonts, f'document {number} export')
            (into / 'reflow').mkdir(exist_ok=True)
            results[f'document {number} reflow'] = reflow(cli, snapshot, into / 'reflow')
        except Exception as error:  # noqa: BLE001
            results[f'document {number}'] = {'error': str(error)[:300]}
    return results


def summarise(results):
    out = []
    for name, report in results.items():
        if 'error' in report or 'skipped' in report:
            out.append(f'{name}: {report}')
        elif 'mean' in report:
            out.append(measure.summary(report).rstrip())
            if report.get('left_out'):
                out.append(f'  left out on reading: {report["left_out"][:6]}')
        else:
            out.append(f'{name}: ' + json.dumps(report, ensure_ascii=False))
    measured = [report for report in results.values() if 'mean' in report]
    if measured:
        worst = max(measured, key=lambda report: report['worst'][0]['bad'] if report['worst'] else 0)
        out.append(f"ALL: {len(measured)} comparisons; mean of means bad {sum(r['mean']['bad'] for r in measured) / len(measured):.3f}, "
                   f"ink F {sum(r['mean']['ink_f'] for r in measured) / len(measured):.3f}; words lost {sum(r['words']['lost'] for r in measured)}"
                   f"/{sum(r['words']['original'] for r in measured)}; worst page: {worst['name']} p{worst['worst'][0]['page']} bad {worst['worst'][0]['bad']:.3f}")
    return '\n'.join(out) + '\n'


def main():
    args = sys.argv[1:]
    fonts = Path(option(args, '--fonts', str(ROOT / 'fixtures' / 'fonts'))).resolve()
    cli = Cli(option(args, '--cli', str(ROOT / 'target' / 'release' / 'editor-cli')), fonts)
    limit = int(option(args, '--limit', '1000000'))
    if len(args) < 2:
        raise SystemExit(__doc__)
    kind, work, files = args[0], Path(args[1]).resolve(), args[2:]
    work.mkdir(parents=True, exist_ok=True)
    if kind == 'booklet':
        results = run_booklet(work, cli, fonts)
    elif kind == 'word':
        results = run_word(work, cli, fonts, files)
    elif kind == 'roundtrip':
        results = run_roundtrip(work, cli, fonts, files[0], limit)
    else:
        raise SystemExit(__doc__)
    text = summarise(results)
    (work / 'summary.txt').write_text(text)
    (work / 'summary.json').write_text(json.dumps(results, ensure_ascii=False, indent=1, default=str))
    print(text, end='')


if __name__ == '__main__':
    main()
