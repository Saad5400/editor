"""Two browser pages writing one document through the server, and a document of the old editor moved under
the server and opened. Usage: sync.py path/to/ed-clm-server path/to/ed-clm-migrate"""
import functools, glob, http.server, os, subprocess, sys, tempfile, threading
from playwright.sync_api import sync_playwright

ROOT = __file__.rsplit('/tools/', 1)[0]
SERVER = sys.argv[1]
MIGRATE = sys.argv[2]
checks = 0

# A document as the old editor stored it: a title, a paragraph with a field, a clause, a table with a
# cell over two columns.
OLD = {"type": "doc", "attrs": {"dir": "rtl"}, "content": [
    {"type": "heading", "attrs": {"level": 1, "textAlign": "center"}, "content": [{"type": "text", "text": "عقد قديم"}]},
    {"type": "paragraph", "content": [
        {"type": "text", "text": "الطرف الأول: "},
        {"type": "variable", "attrs": {"id": "party-1", "name": "اسم الطرف", "type": "text", "value": "شركة المثال"}}]},
    {"type": "clause", "attrs": {"id": "c-1", "ordered": True}, "content": [
        {"type": "clauseTitle", "content": [{"type": "text", "text": "المدة"}]},
        {"type": "clauseBody", "content": [{"type": "paragraph", "content": [{"type": "text", "text": "سنة واحدة تبدأ من تاريخ التوقيع."}]}]}]},
    {"type": "table", "content": [
        {"type": "tableRow", "content": [
            {"type": "tableCell", "attrs": {"colspan": 2}, "content": [{"type": "paragraph", "content": [{"type": "text", "text": "خلية على عمودين"}]}]}]},
        {"type": "tableRow", "content": [
            {"type": "tableCell", "content": [{"type": "paragraph", "content": [{"type": "text", "text": "يمين"}]}]},
            {"type": "tableCell", "content": [{"type": "paragraph", "content": [{"type": "text", "text": "يسار"}]}]}]}]},
]}


class Quiet(http.server.SimpleHTTPRequestHandler):
    def log_message(self, *_):
        pass


def check(what, ok, got=None):
    global checks
    checks += 1
    if not ok:
        raise SystemExit(f'FAILED: {what}: {got!r}')


def whole(page):
    """All the text of the document a page shows, without moving its caret for good."""
    return page.evaluate("""() => {
        const request = (records) => window.editor.send(records);
        const { Request, MOTION } = window.wire;
        request(new Request().press(MOTION.docStart, false).press(MOTION.docEnd, true));
        const text = window.editor.engine.picked_text();
        request(new Request().press(MOTION.docEnd, false));
        return text;
    }""")


def main():
    files = http.server.ThreadingHTTPServer(('127.0.0.1', 0), functools.partial(Quiet, directory=ROOT))
    threading.Thread(target=files.serve_forever, daemon=True).start()
    store = tempfile.mkdtemp(prefix='ed-sync-')
    # Before the server starts, a document of the old editor is moved under it; moved again, it is left.
    import json
    old_file = os.path.join(store, 'old.tsv')
    with open(old_file, 'w', encoding='utf-8') as out:
        out.write('contract-7\t' + json.dumps(OLD, ensure_ascii=False) + '\n')
        out.write('not-a-document\t{"type":"paragraph"}\n')
    moved = subprocess.run([MIGRATE, old_file, os.path.join(store, 'docs')], capture_output=True, text=True)
    check('one old document is moved and one refused', '1 documents moved, 1 not moved' in moved.stdout and moved.returncode != 0, moved.stdout)
    again = subprocess.run([MIGRATE, old_file, os.path.join(store, 'docs')], capture_output=True, text=True)
    check('a document that is stored is not replaced', 'contract-7 is stored already' in again.stdout and '0 documents moved' in again.stdout, again.stdout)
    store = os.path.join(store, 'docs')
    server = subprocess.Popen([SERVER, '127.0.0.1:0', store], stdout=subprocess.PIPE, text=True)
    try:
        address = server.stdout.readline().strip().removeprefix('listening on ')
        url = f'http://127.0.0.1:{files.server_address[1]}/shell/index.html?server=ws://{address}&doc=shared'
        with sync_playwright() as p:
            found = sorted(glob.glob(os.path.expanduser('~/.cache/ms-playwright/chromium-*/chrome-linux*/chrome')))
            browser = p.chromium.launch(executable_path=os.environ.get('ED_CHROME') or (found[-1] if found else None))
            errors = []

            def open_page():
                page = browser.new_page(viewport={'width': 1000, 'height': 800})
                page.on('console', lambda m: errors.append(m.text) if m.type == 'error' else None)
                page.on('pageerror', lambda e: errors.append(str(e)))
                page.goto(url)
                page.wait_for_function('window.editor !== undefined')
                return page

            ann, ben = open_page(), open_page()
            ann.keyboard.type('Ann writes this. ')
            ben.wait_for_function("window.editor.engine && window.editor.state.pages > 0")
            ben.wait_for_timeout(300)
            check('what one writes the other sees', 'Ann writes this.' in whole(ben), whole(ben))
            ben.keyboard.press('Control+End')
            ben.keyboard.type('Ben adds that.')
            ann.wait_for_timeout(300)
            check('and the other way round', 'Ben adds that.' in whole(ann), whole(ann))
            check('both show the same document', whole(ann) == whole(ben), (whole(ann), whole(ben)))
            # Both at once, letter by letter in turn: nothing is lost and both end the same.
            ann.keyboard.press('Control+Home')
            ben.keyboard.press('Control+End')
            for letter in 'together':
                ann.keyboard.type(letter.upper())
                ben.keyboard.type(letter)
            ann.wait_for_timeout(500)
            check('typing at the same time keeps every letter', 'TOGETHER' in whole(ann) and 'together' in whole(ann), whole(ann))
            check('and both end with the same document', whole(ann) == whole(ben), (whole(ann), whole(ben)))
            # Undo takes back the undoer's own letters only.
            before = whole(ben)
            ann.keyboard.press('Control+z')
            ann.wait_for_timeout(300)
            after = whole(ben)
            check('undo takes back only what its user wrote', 'together' in after and 'TOGETHER' not in after, (before, after))
            # A page that is opened later is handed the document as it stands, also after a reload.
            late = open_page()
            check('a page that comes later sees the document', whole(late) == whole(ben), whole(late))
            ann.reload()
            ann.wait_for_function('window.editor !== undefined')
            check('a page loaded again sees the document', whole(ann) == whole(ben), whole(ann))
            # The document moved from the old editor is served like any other, and can be written in.
            old_url = url.replace('doc=shared', 'doc=contract-7')
            old_page = browser.new_page(viewport={'width': 1000, 'height': 800})
            old_page.on('pageerror', lambda e: errors.append(str(e)))
            old_page.goto(old_url)
            old_page.wait_for_function('window.editor !== undefined')
            old_page.wait_for_function('window.editor.state.pages > 0')
            text = whole(old_page)
            check('an old document is opened with its text', all(part in text for part in ['عقد قديم', 'الطرف الأول', 'المدة', 'خلية على عمودين', 'يسار']), text)
            check('its field came over as a field', text.count('\ufffc') == 1, text)
            old_page.keyboard.press('Control+End')
            old_page.keyboard.type(' ثم كُتب فيه')
            second = browser.new_page(viewport={'width': 1000, 'height': 800})
            second.goto(old_url)
            second.wait_for_function('window.editor !== undefined')
            second.wait_for_function('window.editor.state.pages > 0')
            second.wait_for_timeout(300)
            check('what is written in it reaches another page', 'ثم كُتب فيه' in whole(second), whole(second))
            check('the browsers reported no errors', not errors, errors)
            browser.close()
    finally:
        server.terminate()
    # The server started again on the same directory still has the document.
    again = subprocess.Popen([SERVER, '127.0.0.1:0', store], stdout=subprocess.PIPE, text=True)
    try:
        check('the server starts again on what it stored', again.stdout.readline().startswith('listening on'))
        check('the document is kept in a directory of its own', os.path.isdir(os.path.join(store, 'shared')))
    finally:
        again.terminate()
    print(f'sync-test: {checks} checks passed with two browser pages and a server')


main()
