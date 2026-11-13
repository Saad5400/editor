"""A browser's user who does anything: keys, clicks, drags, the bar's buttons, commands and pasted
HTML at random, from a seed. Usage: monkey.py [browser] [seed] [steps]

After every stretch of steps the page must have thrown nothing and still answer; at the end what
was made must open again from its snapshot with the same words, and undone step by step must be
the empty document it started as."""
import functools, http.server, random, sys, threading
from playwright.sync_api import sync_playwright

ROOT = __file__.rsplit('/tools/', 1)[0]


class Quiet(http.server.SimpleHTTPRequestHandler):
    def log_message(self, *_):
        pass


def serve():
    server = http.server.ThreadingHTTPServer(('127.0.0.1', 0), functools.partial(Quiet, directory=ROOT))
    threading.Thread(target=server.serve_forever, daemon=True).start()
    return server

WORDS = ['/', '/', '/ti', '/جد', 'العقد', 'الطرف الأول', 'بند', 'agreement', 'Party', '2026', '١٢٣', ' ', ' ', '.', '،', 'ﷺ', 'é', '👍', '> ', '- ', '1. ', '# ', '---', 'https://example.com ']
KEYS = ['Escape', 'Enter', 'Enter', 'Backspace', 'Backspace', 'Delete', 'ArrowLeft', 'ArrowRight', 'ArrowUp', 'ArrowDown', 'Home', 'End', 'Tab', 'Shift+Tab',
        'Shift+ArrowLeft', 'Shift+ArrowRight', 'Shift+ArrowUp', 'Shift+ArrowDown', 'Shift+Home', 'Shift+End', 'Shift+Enter',
        'ControlOrMeta+a', 'ControlOrMeta+z', 'ControlOrMeta+z', 'ControlOrMeta+y', 'ControlOrMeta+b', 'ControlOrMeta+i', 'ControlOrMeta+u', 'ControlOrMeta+e',
        'ControlOrMeta+ArrowLeft', 'ControlOrMeta+ArrowRight', 'ControlOrMeta+Shift+ArrowRight', 'ControlOrMeta+Home', 'ControlOrMeta+End',
        'ControlOrMeta+Alt+1', 'ControlOrMeta+Alt+2', 'ControlOrMeta+Alt+0', 'ControlOrMeta+Shift+7', 'ControlOrMeta+Shift+8', 'ControlOrMeta+Shift+b',
        'ControlOrMeta+Shift+l', 'ControlOrMeta+Shift+e', 'ControlOrMeta+Shift+r', 'ControlOrMeta+Shift+j', 'Alt+Shift+ArrowUp', 'Alt+Shift+ArrowDown',
        'ControlOrMeta+.', 'ControlOrMeta+,', 'PageDown', 'PageUp', 'ControlOrMeta+x']
HTML = [
    '<p>one <b>two</b> <i>three</i></p><ul><li>a</li><li>b<ul><li>c</li></ul></li></ul>',
    '<table><tr><td>a</td><td colspan="2">b</td></tr><tr><td rowspan="2">c</td><td>d</td><td>e</td></tr><tr><td>f</td><td>g</td></tr></table>',
    '<h2>عنوان</h2><blockquote><p>اقتباس</p></blockquote><ol><li>أول</li><li>ثان</li></ol>',
    '<p style="text-align:center"><span style="font-size:20pt;color:#c00">large</span> <a href="https://example.com">link</a> <code>code</code> x<sup>2</sup></p><hr>',
    '<div><div><p>deep</p></div><table><tr><td><table><tr><td>inner</td></tr></table></td></tr></table></div>',
]
COMMANDS = [
    ('insert-table', lambda r: {'rows': r.randint(1, 4), 'cols': r.randint(1, 4)}),
    ('add-row', lambda r: {}), ('add-column', lambda r: {}), ('delete-row', lambda r: {}), ('delete-column', lambda r: {}),
    ('duplicate-row', lambda r: {}), ('duplicate-column', lambda r: {}), ('merge-cells', lambda r: {}), ('split-cell', lambda r: {}),
    ('delete-table', lambda r: {}), ('pick-row', lambda r: {}), ('pick-column', lambda r: {}), ('pick-table', lambda r: {}),
    ('set-table-header', lambda r: {'rows': r.randint(1, 2)}), ('set-rows-whole', lambda r: {'value': r.random() < 0.5}),
    ('set-table-lines', lambda r: r.choice([{}, {'value': 'none'}, {'value': 'between'}])),
    ('set-cell-fill', lambda r: r.choice([{}, {'value': 0xFFEE00FF}])), ('set-cell-align', lambda r: r.choice([{}, {'value': 'middle'}, {'value': 'bottom'}])),
    ('set-row-height', lambda r: {'height': r.randint(10, 200) * 64}), ('set-column-width', lambda r: r.choice([{}, {'width': r.randint(20, 300) * 64}])),
    ('set-table-side', lambda r: r.choice([{}, {'value': 'other'}])), ('set-table-lock', lambda r: {'value': r.random() < 0.5}),
    ('set-table-lines', lambda r: r.choice([{'color': 0xCC0000FF}, {'color': None}])),
    ('insert-image', lambda r: {'src': '/fixtures/images/red.png', 'width': r.randint(10, 200) * 64, 'height': r.randint(10, 120) * 64}),
    ('set-image-lock', lambda r: {'index': 0, 'value': r.random() < 0.5}), ('set-image-place', lambda r: r.choice([{'index': 0}, {'index': 0, 'x': r.randint(-50, 300) * 64, 'y': r.randint(-50, 300) * 64}])),
    ('set-image-size', lambda r: {'index': 0, 'width': r.randint(10, 300) * 64, 'height': r.randint(10, 300) * 64}),
    ('insert-note', lambda r: r.choice([{}, {'text': 'حاشية'}])), ('insert-note', lambda r: {'text': 'note'}), ('remove-note', lambda r: {}),
    ('insert-rule', lambda r: {}), ('toggle-quote', lambda r: {}), ('toggle-code', lambda r: {}),
    ('toggle-list', lambda r: {'kind': r.choice(['bullet', 'decimal', 'abjad', 'legal', 'arabic-indic'])}),
    ('indent-list', lambda r: {}), ('outdent-list', lambda r: {}),
    ('set-heading', lambda r: {'level': r.randint(0, 4)}), ('set-heading-numbered', lambda r: {'value': r.random() < 0.5}),
    ('set-align', lambda r: {'value': r.choice(['start', 'center', 'end', 'justify'])}), ('set-direction', lambda r: {'value': r.choice(['rtl', 'ltr'])}),
    ('set-size', lambda r: r.choice([{}, {'value': r.choice([8, 12, 18, 36]) * 64}])), ('set-color', lambda r: r.choice([{}, {'value': 0xCC0000FF}])),
    ('set-highlight', lambda r: r.choice([{}, {'value': 0xFFF200FF}])), ('set-raise', lambda r: r.choice([{}, {'value': 'super'}, {'value': 'sub'}])),
    ('set-link', lambda r: r.choice([{}, {'value': 'https://example.com/a'}])),
    ('set-line-height', lambda r: r.choice([{}, {'percent': r.randint(80, 300)}])),
    ('set-tabs', lambda r: r.choice([{}, {'value': '6400:e:d;12800:c'}])),
    ('set-block-fill', lambda r: r.choice([{}, {'value': 0xEEF4FFFF}])), ('set-block-edges', lambda r: r.choice([{}, {'value': 'tb'}, {'value': 'tbse'}])),
    ('insert-clause', lambda r: {'id': f'c{r.randint(0, 10 ** 9)}'}), ('unwrap-clause', lambda r: {}), ('remove-clause', lambda r: {}),
    ('insert-field', lambda r: {'id': f'f{r.randint(0, 10 ** 9)}', 'name': 'حقل', 'type': r.choice(['text', 'date', 'signature']), 'width': 9600, 'height': 1152,
                                **({'x': 6400, 'y': 640} if r.random() < 0.3 else {})}),
    ('set-field', lambda r: {'value': r.choice(['', 'قيمة', '2026-11-12'])}), ('remove-field', lambda r: {}),
    ('set-footer', lambda r: r.choice([{}, {'text': 'صفحة {page} من {pages}', 'align': 'center'}])),
    ('set-header', lambda r: r.choice([{}, {'text': 'عقد', 'align': 'start'}])),
    ('add-comment', lambda r: {'text': 'ملاحظة', 'who': 'Ann'}),
    ('move-block-up', lambda r: {}), ('move-block-down', lambda r: {}), ('remove-block', lambda r: {}),
    ('set-page', lambda r: r.choice([{}, {'width': 595 * 64, 'height': 842 * 64}, {'width': 420 * 64, 'height': 595 * 64}])),
]
VIEW = "document.querySelector('ed-editor').view"


def main():
    asked = (sys.argv[1:] + ['chromium'])[0]
    seed = int((sys.argv[2:] + ['1'])[0])
    steps = int((sys.argv[3:] + ['600'])[0])
    rand = random.Random(seed)
    server = serve()
    url = f'http://127.0.0.1:{server.server_address[1]}/shell/element.html?toolbar&menus'
    with sync_playwright() as p:
        import glob, os
        found = sorted(glob.glob(os.path.expanduser('~/.cache/ms-playwright/chromium-*/chrome-linux*/chrome')))
        chrome = os.environ.get('ED_CHROME') or (found[-1] if found else None)
        browser = p.chromium.launch(executable_path=chrome) if asked == 'chromium' else getattr(p, asked).launch()
        page = browser.new_page(viewport={'width': 1100, 'height': 800})
        faults = []
        page.on('console', lambda m: faults.append(m.text) if m.type == 'error' else None)
        page.on('pageerror', lambda e: faults.append(str(e)))
        page.goto(url)
        page.wait_for_function("window.heard.includes('ready')")
        page.evaluate(f"{VIEW}.focus()")
        done = []

        def point():
            boxes = page.evaluate("[...document.querySelectorAll('.ed-page')].map((page) => { const box = page.getBoundingClientRect(); return [box.left, box.top, box.width, box.height]; })")
            if not boxes:
                return 300, 300
            box = rand.choice(boxes)
            return box[0] + rand.random() * box[2], min(max(box[1] + rand.random() * box[3], 60), 780)

        def step():
            kind = rand.random()
            if kind < 0.25:
                text = rand.choice(WORDS)
                page.keyboard.type(text)
                return f'type {text!r}'
            if kind < 0.5:
                key = rand.choice(KEYS)
                page.keyboard.press(key)
                return f'key {key}'
            if kind < 0.6:
                x, y = point()
                shift = rand.random() < 0.3
                if shift:
                    page.keyboard.down('Shift')
                page.mouse.click(x, y, click_count=rand.choice([1, 1, 1, 2, 3]))
                if shift:
                    page.keyboard.up('Shift')
                return f'click {x:.0f},{y:.0f}'
            if kind < 0.66:
                (x, y), (to_x, to_y) = point(), point()
                page.mouse.move(x, y)
                page.mouse.down()
                page.mouse.move(to_x, to_y, steps=3)
                page.mouse.up()
                return f'drag {x:.0f},{y:.0f} to {to_x:.0f},{to_y:.0f}'
            if kind < 0.76:
                items = page.evaluate("[...document.querySelectorAll('.ed-bar button:not(:disabled), .ed-bar select:not(:disabled)')].map((item) => [item.dataset.item, item.tagName, [...(item.options ?? [])].map((option) => option.value)])")
                items = [item for item in items if item[0] not in ('picture', 'link', 'color', 'highlight')]
                if not items:
                    return 'no button'
                name, tag, options = rand.choice(items)
                if tag == 'SELECT':
                    value = rand.choice(options)
                    # The bar shows what is so a frame later: a list may be grey by now. Looked at
                    # and chosen from in one step, so that it cannot turn grey in between.
                    chosen = page.evaluate("([name, value]) => { const item = document.querySelector(`.ed-bar [data-item=\"${name}\"]`); if (!item || item.disabled) return false; item.value = value; item.dispatchEvent(new Event('input', { bubbles: true })); item.dispatchEvent(new Event('change', { bubbles: true })); return true; }", [name, value])
                    return f'choose {name}={value}' if chosen else f'choose {name} (grey by then)'
                # The bar may have greyed the button since it was listed, or — a bar over what is
                # picked, or at a picture — gone with it.
                pressed = page.evaluate("(name) => { const item = document.querySelector(`.ed-bar [data-item=\"${name}\"]`); if (!item || item.disabled) return false; item.dispatchEvent(new MouseEvent('mousedown', { bubbles: true, cancelable: true })); item.click(); return true; }", name)
                return f'press {name}' if pressed else f'press {name} (grey by then)'
            if kind < 0.78:
                # A list that is open is chosen from, or the other button of the mouse asks for one.
                offered = page.evaluate("[...document.querySelectorAll('.ed-list button:not(:disabled)')].map((button) => button.dataset.entry).filter((entry) => entry !== 'picture' && entry !== 'paste' && entry !== 'copy' && entry !== 'cut')")
                if offered:
                    entry = rand.choice(offered)
                    page.evaluate("(entry) => document.querySelector(`.ed-list [data-entry=\"${entry}\"]`)?.click()", entry)
                    return f'choose from the list {entry}'
                x, y = point()
                page.mouse.click(x, y, button='right')
                return f'other button {x:.0f},{y:.0f}'
            if kind < 0.8:
                html = rand.choice(HTML)
                page.evaluate(f"(html) => {VIEW}.bring(html)", html)
                return f'bring {HTML.index(html)}'
            if kind < 0.83:
                act = rand.choice([f"{VIEW}.setZoom({rand.choice([0.5, 1, 1.5])})", f"{VIEW}.setReading({rand.choice(['true', 'false'])})", f"{VIEW}.fitWidth()",
                                   f"{VIEW}.setEditable({rand.choice(['true', 'true', 'false'])})", "window.scrollBy(0, 0)", f"{VIEW}.host.scrollBy(0, {rand.randint(-900, 900)})"])
                page.evaluate(act)
                return act
            name, args = rand.choice(COMMANDS)
            said = args(rand)
            refused = page.evaluate(f"([name, args]) => {{ try {{ {VIEW}.run(name, args); return null; }} catch (reason) {{ return String(reason?.message ?? reason); }} }}", [name, said])
            return f'run {name} {said}' + (f' (refused: {refused})' if refused else '')

        def sound(where):
            told = page.evaluate(f"(() => {{ const view = {VIEW}; const blocks = view.ask('blocks'); view.look(); view.ask('cells'); view.ask('fields'); view.ask('clauses'); return [Array.isArray(blocks) && blocks.length > 0, view.state.pages > 0]; }})()")
            if faults or told != [True, True]:
                tail = '\n  '.join(done[-25:])
                raise SystemExit(f'FAILED {where} (browser {asked}, seed {seed}): {faults[:3]} {told}\n  {tail}')

        for at in range(steps):
            done.append(step())
            # A page shown to be read only is written in again before long: most of a run writes.
            if at % 30 == 29:
                page.evaluate(f"{VIEW}.setEditable(true)")
            if at % 25 == 24:
                sound(f'after step {at + 1}')
        page.evaluate(f"(() => {{ const view = {VIEW}; view.setEditable(true); view.setReading(false); view.setZoom(1); }})()")
        import os
        if os.environ.get('MONKEY_ASK'):
            print(page.evaluate(os.environ['MONKEY_ASK'].replace('VIEW', VIEW)))
        sound('at the end')
        # What was made opens again from its snapshot, word for word.
        again = page.evaluate(f"""(async () => {{
            const {{ mount }} = await import('./mount.js');
            const view = {VIEW};
            const host = document.createElement('div');
            host.style.cssText = 'height:400px';
            document.body.append(host);
            const fonts = JSON.parse(document.querySelector('ed-editor').getAttribute('fonts'));
            const other = await mount(host, {{ snapshot: view.engine.snapshot(), fonts }});
            // Every page of both is made before they are compared.
            for (const one of [view, other.view]) {{
                for (let turn = 0; turn < 400 && !one.state.complete; turn += 1) {{
                    one.send(new (await import('./wire.js')).Request().layout(50));
                }}
            }}
            const texts = (view) => JSON.stringify(view.ask('blocks').map((block) => block.text));
            const same = texts(other.view) === texts(view) && other.view.state.pages === view.state.pages;
            const told = [same, view.ask('blocks').length, view.state.pages, other.view.state.pages];
            other.view.destroy();
            host.remove();
            return told;
        }})()""")
        if not again[0] or faults:
            raise SystemExit(f'FAILED on opening again (browser {asked}, seed {seed}): {again} {faults[:3]}')
        # Undone step by step it is the empty document it started as.
        undone = page.evaluate(f"(() => {{ const view = {VIEW}; let steps = 0; while (view.look().canUndo && steps < 100000) {{ view.undo(); steps += 1; }} return [steps, view.ask('blocks').map((block) => block.text), view.state.pages]; }})()")
        if undone[1] != [''] or undone[2] != 1 or faults:
            import os
            if os.environ.get('MONKEY_SAY'):
                print('\n'.join(f'{at + 1} {what}' for at, what in enumerate(done)))
            raise SystemExit(f'FAILED on undoing everything (browser {asked}, seed {seed}): {undone[0]} steps, {undone[1][:5]} on {undone[2]} pages {faults[:3]}')
        browser.close()
    print(f'monkey: {steps} steps from seed {seed} in {asked}: {again[1]} blocks on {again[2]} pages opened again the same, {undone[0]} steps undone to nothing')


main()
