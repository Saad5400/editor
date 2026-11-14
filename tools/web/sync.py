"""Two browser pages writing one document through the server, and a document of the old editor moved under
the server and opened. Usage: sync.py path/to/ed-clm-server path/to/ed-clm-migrate"""
import base64, functools, glob, hashlib, hmac, http.server, os, socket, subprocess, sys, tempfile, threading, time, urllib.error, urllib.parse, urllib.request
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


SECRET = b'the secret the application and the server share, for this test only'


def pass_for(doc, who, seat, secret=SECRET, good_for=600):
    """A pass as the application writes one: five lines, in base64 for URLs, a dot, their HMAC-SHA256."""
    words = f'v1\n{doc}\n{who}\n{seat}\n{int(time.time()) + good_for}'.encode()
    signed = hmac.new(secret, words, hashlib.sha256).hexdigest()
    return base64.urlsafe_b64encode(words).decode().rstrip('=') + '.' + signed


def main():
    # Stopped from outside while it hangs, the test says where it was.
    import faulthandler, signal
    faulthandler.register(signal.SIGTERM, all_threads=False)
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
    secret_file = os.path.join(os.path.dirname(store), 'secret')
    with open(secret_file, 'wb') as out:
        out.write(SECRET + b'\n')
    short_file = os.path.join(os.path.dirname(store), 'short')
    with open(short_file, 'wb') as out:
        out.write(b'too short a secret\n')
    short = subprocess.run([SERVER, '127.0.0.1:0', store, short_file], capture_output=True, text=True)
    nothing = subprocess.run([SERVER, '127.0.0.1:0', store], capture_output=True, text=True)
    check('the server does not start without a secret long enough', short.returncode != 0 and nothing.returncode != 0 and 'secret' in nothing.stderr, (short.stderr, nothing.stderr))
    # A port of its own, so that the server can be stopped and started again where the pages look for it.
    with socket.socket() as probe:
        probe.bind(('127.0.0.1', 0))
        port = probe.getsockname()[1]
    with socket.socket() as probe:
        probe.bind(('127.0.0.1', 0))
        api_port = probe.getsockname()[1]
    fonts = os.path.join(ROOT, 'fixtures', 'fonts')
    start = lambda: subprocess.Popen([SERVER, f'127.0.0.1:{port}', store, secret_file, f'127.0.0.1:{api_port}', fonts], stdout=subprocess.PIPE, text=True)

    def application(doc, what, body, who='backend', seat='owner', signed=True, method='POST'):
        """What the application's own side is answered: the status and the body."""
        path = f'/v1/docs/{doc}/{what}' if what else f'/v1/docs/{doc}'
        request = urllib.request.Request(f'http://127.0.0.1:{api_port}{path}', data=json.dumps(body).encode(), method=method)
        if signed:
            request.add_header('Authorization', f'Bearer {pass_for(doc, who, seat)}')
        try:
            with urllib.request.urlopen(request, timeout=20) as answer:
                return answer.status, json.loads(answer.read())
        except urllib.error.HTTPError as refused:
            return refused.code, json.loads(refused.read())

    server = start()
    try:
        address = server.stdout.readline().strip().removeprefix('listening on ')
        server.stdout.readline()
        base = f'http://127.0.0.1:{files.server_address[1]}/shell/index.html?server=ws://{address}'

        def address_of(doc, who, seat, **more):
            return f'{base}&doc={doc}&pass={urllib.parse.quote(pass_for(doc, who, seat, **more))}'

        url = address_of('shared', 'ann', 'owner')
        with sync_playwright() as p:
            found = sorted(glob.glob(os.path.expanduser('~/.cache/ms-playwright/chromium-*/chrome-linux*/chrome')))
            browser = p.chromium.launch(executable_path=os.environ.get('ED_CHROME') or (found[-1] if found else None))
            errors = []

            def open_page(address=None):
                page = browser.new_page(viewport={'width': 1000, 'height': 800})
                page.on('console', lambda m: errors.append(m.text) if m.type == 'error' else None)
                page.on('pageerror', lambda e: errors.append(str(e)))
                page.goto(address or url)
                page.wait_for_function('window.editor !== undefined')
                return page

            def turned_away(address):
                """Why the server did not let a page in."""
                page = browser.new_page(viewport={'width': 1000, 'height': 800})
                said = []
                page.on('pageerror', lambda e: said.append(str(e)))
                page.goto(address)
                page.wait_for_timeout(700)
                opened = page.evaluate('window.editor !== undefined')
                page.close()
                return (opened, ' '.join(said))

            ann, ben = open_page(), open_page(address_of('shared', 'ben', 'editor'))
            check('each is told the seat their pass gives', (ann.evaluate('window.seat'), ben.evaluate('window.seat')) == ('owner', 'editor'))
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
            late = open_page(address_of('shared', 'rima', 'reader'))
            check('a page that comes later sees the document', whole(late) == whole(ben), whole(late))
            # Who comes in as a reader reads: what they type is taken back, and reaches nobody.
            before = whole(ben)
            late.keyboard.type('a reader writes')
            late.wait_for_timeout(400)
            check('a reader cannot write', whole(ben) == before and whole(late) == before, (whole(late), whole(ben)))
            told = late.evaluate("window.editor.run('insert-text', { text: 'again' })")
            check('and is told so by its own editor at once', 'Denied' in (told.get('refused') or ''), told)
            # Nobody comes in without a pass the application signed for this document, still good.
            turned = [
                turned_away(f'{base}&doc=shared'),
                turned_away(address_of('shared', 'eve', 'owner', secret=b'a secret that eve made up, long enough to try')),
                turned_away(address_of('shared', 'eve', 'owner').replace('doc=shared', 'doc=contract-7')),
                turned_away(address_of('shared', 'eve', 'owner', good_for=-5)),
            ]
            reasons = ['cannot be read', 'nobody signed', 'another document', 'no longer good']
            check('who has no good pass is turned away', all(not opened and reason in said for (opened, said), reason in zip(turned, reasons)), turned)
            ann.reload()
            ann.wait_for_function('window.editor !== undefined')
            check('a page loaded again sees the document', whole(ann) == whole(ben), whole(ann))
            # Each sees where the others write, under the name the application gave them; a caret that
            # moves is seen to move, and one whose page is closed is seen no longer.
            shown = lambda page: page.evaluate("[...window.editor.others.values()].map((other) => other.name).sort()")
            caret_of = lambda page, name: page.evaluate("""(name) => {
                const { others } = window.wire;
                const key = [...window.editor.others].find(([, other]) => other.name === name)?.[0];
                for (let page = 0; page < window.editor.state.pages; page += 1) {
                    const found = others(window.editor.engine.others(page)).find((other) => other.who === key);
                    if (found) return [page, found.x, found.y];
                }
                return null;
            }""", name)
            ann.keyboard.press('Control+Home')
            ben.keyboard.press('Control+End')
            ann.wait_for_timeout(400)
            check('each sees the others by name', shown(ann) == ['ben', 'rima'] and shown(ben) == ['ann', 'rima'] and shown(late) == ['ann', 'ben'], (shown(ann), shown(ben), shown(late)))
            # The same as a list for beside the pages: names in order, each with their caret's colour.
            people = ann.evaluate('window.editor.people()')
            check('who is in the document is listed with the colour each is shown in', [one['name'] for one in people] == ['ben', 'rima'] and [one['who'] for one in people] == ['ben', 'rima'] and all(len(one['color']) == 7 and one['color'].startswith('#') for one in people) and people[0]['color'] != people[1]['color'], people)
            first = caret_of(ben, 'ann')
            own = ann.evaluate('[window.editor.state.caret.page, window.editor.state.caret.x, window.editor.state.caret.y]')
            check("another's caret stands where it stands in their own page", first == own, (first, own))
            ann.keyboard.press('ArrowRight')
            ann.keyboard.press('ArrowRight')
            ann.wait_for_timeout(400)
            moved = caret_of(ben, 'ann')
            check('and moves when they move', moved is not None and moved != first, (first, moved))
            # The name is written over the caret, in the other's colour: blue enough where Ann's caret is.
            label = ben.evaluate("""([page, x, y]) => {
                const canvas = document.querySelectorAll('canvas')[page * 2];
                const ratio = window.devicePixelRatio || 1;
                const k = canvas.width / (window.editor.sheet.width * 64);
                const pixels = canvas.getContext('2d').getImageData(Math.round(x * k), Math.round(y * k - 13 * ratio), Math.round(20 * ratio), Math.round(13 * ratio)).data;
                let coloured = 0;
                for (let at = 0; at < pixels.length; at += 4) {
                    if (pixels[at] < 200 || pixels[at + 1] < 200) coloured += 1;
                }
                return coloured / (pixels.length / 4);
            }""", moved)
            check('their name is written over their caret', label > 0.5, label)
            if os.environ.get('ED_SHOTS'):
                ben.screenshot(path=os.path.join(os.environ['ED_SHOTS'], 'others.png'))
            late.close()
            ann.wait_for_timeout(300)
            check('who closes their page is seen no longer', shown(ann) == ['ben'] and shown(ben) == ['ann'], (shown(ann), shown(ben)))
            # The application's own side, with no browser: it reads the document's blocks, and what it
            # writes by a block's name is seen in the open pages.
            ann.keyboard.press('Control+Home')
            ann.evaluate("window.editor.run('set-ref', { value: 'opening' })")
            ann.wait_for_timeout(300)
            status, read = application('shared', 'ask', {'question': 'blocks', 'args': {'ref': 'opening'}}, seat='reader')
            check('the application reads a block by its name over HTTP', status == 200 and len(read['records']) == 1 and read['records'][0]['text'] in whole(ann), (status, read))
            status, done = application('shared', 'run', {'command': 'add-block', 'args': {'after': 'opening', 'text': 'Written by the application.'}})
            ben.wait_for_timeout(400)
            check('what it writes is seen in the open pages', (status, done) == (200, {'changed': True}) and 'Written by the application.' in whole(ben) and whole(ann) == whole(ben), (status, done, whole(ben)))
            as_reader = application('shared', 'run', {'command': 'add-block', 'args': {'after': 'opening', 'text': 'no'}}, seat='reader')
            unsigned = application('shared', 'ask', {'question': 'blocks'}, signed=False)
            check('a reader writes nothing there, and nobody asks without a pass', as_reader[0] == 422 and unsigned[0] == 401 and 'no' not in whole(ben).split(), (as_reader, unsigned))
            # The document as a PDF file, made by the server for the application: read back with tools
            # from outside.
            asked = urllib.request.Request(f'http://127.0.0.1:{api_port}/v1/docs/shared/pdf')
            asked.add_header('Authorization', f"Bearer {pass_for('shared', 'backend', 'reader')}")
            with urllib.request.urlopen(asked, timeout=20) as answer:
                kind, made = answer.headers['content-type'], answer.read()
            pdf_file = os.path.join(os.path.dirname(store), 'shared.pdf')
            with open(pdf_file, 'wb') as out:
                out.write(made)
            words = subprocess.run(['pdftotext', pdf_file, '-'], capture_output=True, text=True).stdout
            info = subprocess.run(['pdfinfo', pdf_file], capture_output=True, text=True).stdout
            check('the server makes the document a PDF file for the application', kind == 'application/pdf' and 'Written by the application.' in words and 'Pages:           1' in info and 'A4' in info, (kind, words[:200], info))
            # The same document as a Word file: a zip file whose document part is XML that says the
            # same words.
            asked = urllib.request.Request(f'http://127.0.0.1:{api_port}/v1/docs/shared/docx')
            asked.add_header('Authorization', f"Bearer {pass_for('shared', 'backend', 'reader')}")
            with urllib.request.urlopen(asked, timeout=20) as answer:
                kind, made = answer.headers['content-type'], answer.read()
            import io, zipfile
            import xml.etree.ElementTree as ET
            box = zipfile.ZipFile(io.BytesIO(made))
            said = ET.fromstring(box.read('word/document.xml'))
            in_word = ''.join(t.text or '' for t in said.iter('{http://schemas.openxmlformats.org/wordprocessingml/2006/main}t'))
            check('the server makes the document a Word file for the application', kind.endswith('wordprocessingml.document') and box.testzip() is None and 'Written by the application.' in in_word, (kind, in_word[:200]))
            unsigned = urllib.request.Request(f'http://127.0.0.1:{api_port}/v1/docs/shared/docx')
            try:
                urllib.request.urlopen(unsigned, timeout=20)
                refused = None
            except urllib.error.HTTPError as error:
                refused = error.code
            check('nobody is handed a Word file without a pass', refused == 401, refused)
            # A suggester's page suggests from the start: what it writes is in everyone's text and is
            # listed, with who made it, for whoever may answer it — on the pages and for the application.
            olga = open_page(address_of('review', 'olga', 'owner'))
            olga.keyboard.type('The price is fixed.')
            olga.wait_for_timeout(400)
            sam = open_page(address_of('review', 'sam', 'suggester') + '&who=Sam')
            sam.wait_for_function("window.editor.state.pages > 0")
            sam.wait_for_timeout(300)
            sam.keyboard.press('Control+End')
            sam.keyboard.type(' Maybe.')
            olga.wait_for_timeout(600)
            listed = olga.evaluate("window.editor.ask('suggestions')")
            status, heard = application('review', 'ask', {'question': 'suggestions'}, seat='reader')
            check('what a suggester writes is a suggestion everyone sees, listed with its maker', 'Maybe.' in whole(olga) and len(listed) == 1 and listed[0]['inserted'] == ' Maybe.' and listed[0]['who'] == 'Sam' and listed[0]['page'] == 0 and (status, heard['records'][0]['inserted']) == (200, ' Maybe.'), (listed, status, heard))
            name = listed[0]['id']
            sam.evaluate(f"window.editor.run('accept-suggestion', {{ id: '{name}' }})")
            sam.wait_for_timeout(300)
            still = olga.evaluate("window.editor.ask('suggestions').length")
            olga.evaluate(f"window.editor.run('reject-suggestion', {{ id: '{name}' }})")
            sam.wait_for_timeout(600)
            after = sam.evaluate("window.editor.ask('suggestions')")
            check('a suggester cannot accept it; rejected by the owner, it is gone from every page', still == 1 and after == [] and 'Maybe' not in whole(sam) and whole(sam) == whole(olga) == 'The price is fixed.', (still, after, whole(sam), whole(olga)))
            # A comment one writes about a word is on the other's page at once, with its colour's place,
            # and the application reads it; taken away by the one, it is gone for the other.
            olga.keyboard.press('Control+Home')
            olga.keyboard.press('Control+Shift+ArrowRight')
            olga.evaluate("window.editor.run('add-comment', { text: 'Which price?', who: 'Olga' })")
            sam.wait_for_timeout(600)
            seen = sam.evaluate("window.editor.ask('comments')")
            status, heard = application('review', 'ask', {'question': 'comments'}, seat='reader')
            check('a comment is seen by everyone in the room and read by the application', len(seen) == 1 and (seen[0]['who'], seen[0]['text'], seen[0]['about'].strip()) == ('Olga', 'Which price?', 'The') and 'x' in seen[0] and status == 200 and heard['records'][0]['text'] == 'Which price?', (seen, status, heard))
            sam.evaluate(f"window.editor.run('reply-comment', {{ id: '{seen[0]['id']}', text: 'The fixed one.', who: 'Sam' }})")
            olga.wait_for_timeout(600)
            thread = olga.evaluate("window.editor.ask('comments').map((c) => [c.who, c.text])")
            olga.evaluate(f"window.editor.run('remove-comment', {{ id: '{seen[0]['id']}' }})")
            sam.wait_for_timeout(600)
            check('a suggester answers it; taken away, the thread is gone from every page', thread == [['Olga', 'Which price?'], ['Sam', 'The fixed one.']] and sam.evaluate("window.editor.ask('comments')") == [] and whole(sam) == 'The price is fixed.', (thread, whole(sam)))
            # The application gives the owner a reader's seat while she is in the room: her page is
            # told at once and writes no more, nor does the server take what a page might still send;
            # given her seat back, she writes again.
            status, moved = application('review', 'seats', {'who': 'olga', 'seat': 'reader'})
            olga.wait_for_timeout(500)
            seat = olga.evaluate("window.link.seat")
            olga.keyboard.press('Control+End')
            olga.keyboard.type(' More.')
            olga.wait_for_timeout(500)
            check('a seat taken away while its holder is in the room stops her writing at once', (status, moved.get('moved'), seat) == (200, 1, 'reader') and whole(olga) == whole(sam) == 'The price is fixed.', (status, moved, seat, whole(olga), whole(sam)))
            status, moved = application('review', 'seats', {'who': 'olga', 'seat': 'owner'})
            olga.wait_for_timeout(500)
            olga.keyboard.press('Control+End')
            olga.keyboard.type(' More.')
            sam.wait_for_timeout(700)
            check('given the seat back, she writes again', (status, olga.evaluate("window.link.seat")) == (200, 'owner') and whole(olga) == whole(sam) == 'The price is fixed. More.', (status, whole(olga), whole(sam)))
            status, said = application('review', 'seats', {'seat': 'king'})
            check('a seat nobody knows is given to nobody', status in (400, 422) and 'error' in said, (status, said))
            sam.close()
            olga.close()
            # A document of several pages is a file of as many, with its last words on its last page.
            line = 'A paragraph long enough to take a few lines of its page when it is set in type. ' * 4
            for number in range(30):
                application('long-one', 'run' if number else 'ask', {'command': 'add-block', 'args': {'after': f'p{number - 1}', 'text': f'{line}Paragraph {number}.', 'ref': f'p{number}'}} if number else {'question': 'blocks'})
                if number == 0:
                    # The first block of a new document is written by an editor: a page names it.
                    first = open_page(address_of('long-one', 'ann', 'owner'))
                    first.evaluate("window.editor.run('set-ref', { value: 'p0' })")
                    first.wait_for_timeout(300)
                    first.close()
            asked = urllib.request.Request(f'http://127.0.0.1:{api_port}/v1/docs/long-one/pdf')
            asked.add_header('Authorization', f"Bearer {pass_for('long-one', 'backend', 'reader')}")
            with urllib.request.urlopen(asked, timeout=20) as answer:
                made = answer.read()
            long_file = os.path.join(os.path.dirname(store), 'long.pdf')
            with open(long_file, 'wb') as out:
                out.write(made)
            info = subprocess.run(['pdfinfo', long_file], capture_output=True, text=True).stdout
            count = int(info.split('Pages:')[1].split()[0])
            last_page = subprocess.run(['pdftotext', '-f', str(count), '-l', str(count), long_file, '-'], capture_output=True, text=True).stdout
            check('a long document is a file of all its pages', count >= 3 and 'Paragraph 29.' in last_page, (count, last_page[-200:]))
            # A document made out of another by the application: opened, it holds the other's words;
            # written in, it leaves the other as it was; then it is taken away.
            made = application('copy-of-shared', '', {'copy_of': 'shared'}, method='PUT')
            copy = open_page(address_of('copy-of-shared', 'ann', 'owner'))
            copy.wait_for_function('window.editor.state.pages > 0')
            same = whole(copy) == whole(ann)
            copy.keyboard.type('Only in the copy. ')
            copy.wait_for_timeout(400)
            check('the application makes a document out of another', made == (200, {'made': True}) and same and 'Only in the copy.' in whole(copy) and 'Only in the copy.' not in whole(ann), (made, same, whole(copy)[:80]))
            in_use = application('copy-of-shared', '', {}, method='DELETE')
            copy.close()
            ann.wait_for_timeout(300)
            gone = application('copy-of-shared', '', {}, method='DELETE')
            by_reader = application('shared', '', {}, seat='reader', method='DELETE')
            check('and takes one away, once nobody is in it', in_use[0] == 422 and gone == (200, {'removed': True}) and by_reader[0] == 401 and not os.path.exists(os.path.join(store, 'copy-of-shared')), (in_use, gone, by_reader))
            # Versions, from the page itself: one is saved, more is written, the differences are shown
            # and told, and the document goes back to the version — for everyone.
            saved = ann.evaluate("window.link.saveVersion('before the change').then((all) => all.map((one) => [Number(one.seq), one.name]))")
            ann.keyboard.press('Control+End')
            ann.keyboard.type(' Added after the version.')
            ann.wait_for_timeout(300)
            differs = ann.evaluate("""async () => {
                const all = await window.link.versions();
                window.old = await window.link.version(all[all.length - 1].seq);
                return window.editor.compare(window.old).map((one) => [one.what, one.text]);
            }""")
            check('the page saves a version and is shown what differs from it', saved[-1][1] == 'before the change' and ['inserted', ' Added after the version.'] in differs, (saved, differs))
            if os.environ.get('ED_SHOTS'):
                ann.screenshot(path=os.path.join(os.environ['ED_SHOTS'], 'compare.png'))
            refused = ann.evaluate("window.link.version(999999n).then(() => 'handed', (why) => why.message)")
            ann.evaluate("window.editor.compare(null)")
            ann.evaluate("window.editor.restoreTo(window.old)")
            ben.wait_for_timeout(400)
            check('and goes back to it, for everyone', 'no such version' in refused and 'Added after the version.' not in whole(ben) and whole(ann) == whole(ben), (refused, whole(ben)[-80:]))
            # A page whose connection is cut goes on writing, comes back by itself, and nothing is lost.
            ben.evaluate('window.link.socket.close()')
            ben.wait_for_function("window.linkState === 'away'")
            ben.keyboard.press('Control+End')
            ben.keyboard.type(' Ben while cut off.')
            ann.keyboard.press('Control+Home')
            ann.keyboard.type('Ann meanwhile. ')
            ben.wait_for_function("window.linkState === 'live'", timeout=10000)
            ann.wait_for_timeout(400)
            both = (whole(ann), whole(ben))
            check('and sees the others again', shown(ben) == ['ann'] and shown(ann) == ['ben'], (shown(ann), shown(ben)))
            check('a page cut off comes back with what it wrote and what it missed', both[0] == both[1] and 'Ben while cut off.' in both[0] and 'Ann meanwhile.' in both[0], both)
            # The server itself stops and starts again while the pages are open and written in.
            server.terminate()
            server.wait()
            ann.wait_for_function("window.linkState === 'away'", timeout=10000)
            ben.wait_for_function("window.linkState === 'away'", timeout=10000)
            ann.keyboard.type('Ann with no server. ')
            ben.keyboard.type(' Ben with no server.')
            server = start()
            server.stdout.readline()
            server.stdout.readline()
            ann.wait_for_function("window.linkState === 'live'", timeout=15000)
            ben.wait_for_function("window.linkState === 'live'", timeout=15000)
            ann.wait_for_timeout(600)
            both = (whole(ann), whole(ben))
            check('pages outlive the server stopping and starting', both[0] == both[1] and 'Ann with no server.' in both[0] and 'Ben with no server.' in both[0], both)
            ann.keyboard.type('After. ')
            ben.wait_for_timeout(400)
            check('and write on together afterwards', 'After.' in whole(ben) and whole(ann) == whole(ben), (whole(ann), whole(ben)))
            # The document moved from the old editor is served like any other, and can be written in.
            old_url = address_of('contract-7', 'ann', 'owner')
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
            # A clause folded on one page is whole on the other, and stays folded while the other
            # puts another wording in its place.
            folded = second.evaluate("[window.editor.fold('c-1'), window.editor.folded()]")
            old_page.evaluate("window.editor.run('set-clause-wording', { id: 'c-1', text: 'سنتان من تاريخ التوقيع.' })")
            second.wait_for_function("window.editor.text().includes('سنتان')")
            here = second.evaluate("[window.editor.folded(), window.editor.ask('clauses').map((clause) => clause.folded)]")
            there = old_page.evaluate("[window.editor.folded(), window.editor.ask('clauses').map((clause) => clause.folded)]")
            check('a clause folded on one page is folded on that page alone, also while another writes in it',
                  folded == [True, ['c-1']] and here == [['c-1'], [True]] and there == [[], [False]], (folded, here, there))
            # While the server was stopped the pages' tries to come back were refused: that is no fault.
            errors = [error for error in errors if 'ERR_CONNECTION_REFUSED' not in error]
            check('the browsers reported no errors', not errors, errors)
            browser.close()
    finally:
        server.terminate()
    # The server started again on the same directory still has the document.
    again = start()
    try:
        check('the server starts again on what it stored', again.stdout.readline().startswith('listening on'))
        again.stdout.readline()
        check('the document is kept in a directory of its own', os.path.isdir(os.path.join(store, 'shared')))
    finally:
        again.terminate()
    print(f'sync-test: {checks} checks passed with two browser pages and a server')


main()
