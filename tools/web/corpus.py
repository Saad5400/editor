"""Open every Word file of a directory in the built editor, in a real browser, and say what came
of each: whether it was read, how many blocks and pages it made, how long it took, and what the
page said went wrong. Usage: corpus.py <directory of .docx files> [file for the table]

The words of each file as LibreOffice reads them (`soffice --convert-to txt`), where it is there,
are counted against the words that came over. With ED_SNAPSHOTS set to a directory, each document
is also stored there as the editor stores one, for `ed-clm-server`'s `files` example to make a
PDF and a Word file of."""
import base64, functools, glob, http.server, json, os, re, subprocess, sys, tempfile, threading, time
from playwright.sync_api import sync_playwright

ROOT = __file__.rsplit('/tools/', 1)[0]


class Quiet(http.server.SimpleHTTPRequestHandler):
    def log_message(self, *_):
        pass


def serve():
    handler = functools.partial(Quiet, directory=ROOT)
    server = http.server.ThreadingHTTPServer(('127.0.0.1', 0), handler)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    return server


def words(text):
    return len(re.findall(r'\w+', text))


def said_by_office(path, into):
    """The file's words as LibreOffice reads them, or None where it is not there or gives up."""
    try:
        subprocess.run(['soffice', '--headless', '--convert-to', 'txt:Text', '--outdir', into, path], capture_output=True, timeout=180, check=True)
        name = os.path.splitext(os.path.basename(path))[0] + '.txt'
        return open(os.path.join(into, name), encoding='utf-8', errors='replace').read()
    except Exception:
        return None


OPEN = """async (base64) => {
    const { mount } = await import('/shell/mount.js');
    const fonts = [{ family: 'amiri', url: '/fixtures/fonts/Amiri-Regular.ttf' }, { family: 'crimson', url: '/fixtures/fonts/CrimsonText-Regular.ttf' }];
    const host = document.createElement('div');
    host.style.cssText = 'position:fixed;left:0;top:0;width:900px;height:700px;overflow:auto;opacity:0.01';
    document.body.replaceChildren(host);
    const { view } = await mount(host, { fonts });
    const bytes = Uint8Array.from(atob(base64), (c) => c.charCodeAt(0));
    const started = performance.now();
    const read = await view.bringWord(new Blob([bytes]), { sheet: true });
    const took = performance.now() - started;
    // Every page made, a few at a time, as a page does it between the user's doings.
    const until = performance.now() + 60000;
    while (!view.state.complete && performance.now() < until) {
        await new Promise((done) => setTimeout(done, 50));
    }
    const blocks = view.ask('blocks');
    const text = blocks.map((block) => block.text).join('\\n');
    const stored = view.engine.snapshot();
    let packed = '';
    for (let at = 0; at < stored.length; at += 32768) {
        packed += String.fromCharCode(...stored.subarray(at, at + 32768));
    }
    return { snapshot: btoa(packed), read, took, laid: performance.now() - started, blocks: blocks.length, pages: view.state.pages, complete: view.state.complete === true, tables: new Set(view.ask('cells').map((cell) => cell.table)).size, images: view.ask('images').length, text };
}"""


def main():
    files = sorted(glob.glob(os.path.join(sys.argv[1], '*.docx')))
    server = serve()
    rows, failed = [], 0
    with tempfile.TemporaryDirectory() as scratch, sync_playwright() as p:
        browser = p.chromium.launch()
        for path in files:
            name = os.path.basename(path)
            page = browser.new_page(viewport={'width': 1200, 'height': 900})
            errors = []
            page.on('pageerror', lambda error: errors.append(str(error)[:160]))
            page.on('console', lambda message: errors.append(message.text[:160]) if message.type == 'error' else None)
            row = {'name': name, 'bytes': os.path.getsize(path)}
            try:
                page.goto(f'http://127.0.0.1:{server.server_address[1]}/shell/plain.html')
                payload = base64.b64encode(open(path, 'rb').read()).decode()
                page.set_default_timeout(240000)
                row.update(page.evaluate(OPEN, payload))
                stored = row.pop('snapshot', None)
                if stored and os.environ.get('ED_SNAPSHOTS'):
                    with open(os.path.join(os.environ['ED_SNAPSHOTS'], os.path.splitext(name)[0] + '.ed'), 'wb') as out:
                        out.write(base64.b64decode(stored))
                office = said_by_office(path, scratch)
                row['words'] = words(row.pop('text'))
                row['office'] = words(office) if office is not None else None
            except Exception as error:
                row['crash'] = str(error)[:200]
            row['errors'] = errors[:3]
            page.close()
            ok = row.get('read') and row.get('complete') and not row.get('crash') and not errors
            failed += 0 if ok else 1
            rows.append(row)
            share = '' if not row.get('office') else f"{100 * row.get('words', 0) / max(row['office'], 1):.0f}% of words"
            print(f"{'ok  ' if ok else 'FAIL'} {name:44} {row.get('blocks', '-'):>6} blocks {row.get('pages', '-'):>4} pages {row.get('tables', '-'):>3} tables {row.get('images', '-'):>3} pictures {row.get('took', 0) / 1000:6.1f}s read {row.get('laid', 0) / 1000:6.1f}s laid {share} {row.get('crash', '')} {' '.join(errors[:1])}", flush=True)
        browser.close()
    if len(sys.argv) > 2:
        json.dump(rows, open(sys.argv[2], 'w'), ensure_ascii=False, indent=1)
    print(f'corpus: {len(rows) - failed} of {len(rows)} files read and laid out without a fault')
    return 1 if failed else 0


if __name__ == '__main__':
    sys.exit(main())
