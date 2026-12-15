"""Drive the built editor in a real browser. Usage: test.py [directory for screenshots]

The browser is the one named in ED_CHROME, else a Chromium that Playwright downloaded before, else
the one this Playwright wants."""
import base64, functools, glob, http.server, os, re, subprocess, sys, tempfile, threading
from playwright.sync_api import sync_playwright
import word_files

ROOT = __file__.rsplit('/tools/', 1)[0]
# A folder for pictures of the pages, where one is named; a browser's name is no folder.
SHOTS = sys.argv[1] if len(sys.argv) > 1 and sys.argv[1] not in ('chromium', 'webkit', 'firefox') else None


class Quiet(http.server.SimpleHTTPRequestHandler):
    def log_message(self, *_):
        pass


# A clipboard event made by a script carries the data it was made with in every browser:
# Firefox makes such an event with a clipboard of its own, which a script cannot fill.
CLIPBOARD = """(() => {
    const Native = window.ClipboardEvent;
    window.ClipboardEvent = function (type, init = {}) {
        const event = new Native(type, init);
        if (init.clipboardData) {
            Object.defineProperty(event, 'clipboardData', { value: init.clipboardData });
        }
        return event;
    };
})()"""


def serve():
    handler = functools.partial(Quiet, directory=ROOT)
    server = http.server.ThreadingHTTPServer(('127.0.0.1', 0), handler)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    return server


# The ink on a page's canvas: how many pixels are not white, and the box around them, in CSS pixels.
INK = """(page) => {
    const canvas = document.querySelector(`.ed-page[data-page="${page}"] canvas`);
    if (!canvas) return null;
    const { width, height } = canvas;
    const data = canvas.getContext('2d').getImageData(0, 0, width, height).data;
    let count = 0, left = width, top = height, right = 0, bottom = 0, blue = 0;
    for (let y = 0; y < height; y += 1) for (let x = 0; x < width; x += 1) {
        const at = (y * width + x) * 4;
        if (data[at] > 250 && data[at + 1] > 250 && data[at + 2] > 250) continue;
        count += 1;
        if (data[at + 2] > data[at] + 40) blue += 1;
        left = Math.min(left, x); right = Math.max(right, x); top = Math.min(top, y); bottom = Math.max(bottom, y);
    }
    const k = canvas.clientWidth / width;
    return { count, blue, left: left * k, top: top * k, right: right * k, bottom: bottom * k };
}"""

# The longest grey or dark line across a page's canvas, as a share of its width: a table's lines are light grey.
RULED = """(page) => {
    const canvas = document.querySelector(`.ed-page[data-page="${page}"] canvas`);
    const { width, height } = canvas;
    const data = canvas.getContext('2d').getImageData(0, 0, width, height).data;
    let longest = 0;
    for (let y = 0; y < height; y += 1) {
        let run = 0;
        for (let x = 0; x < width; x += 1) {
            const at = (y * width + x) * 4;
            const [r, g, b] = [data[at], data[at + 1], data[at + 2]];
            run = r < 240 && Math.abs(r - g) < 12 && Math.abs(g - b) < 12 ? run + 1 : 0;
            longest = Math.max(longest, run);
        }
    }
    return longest / width;
}"""

# The box around the red pixels of a page's canvas, in CSS pixels.
REDS = """(page) => {
    const canvas = document.querySelector(`.ed-page[data-page="${page}"] canvas`);
    const { width, height } = canvas;
    const data = canvas.getContext('2d').getImageData(0, 0, width, height).data;
    let left = width, top = height, right = 0, bottom = 0;
    for (let y = 0; y < height; y += 1) for (let x = 0; x < width; x += 1) {
        const at = (y * width + x) * 4;
        if (data[at] > 150 && data[at + 1] < 80 && data[at + 2] < 80) {
            left = Math.min(left, x); right = Math.max(right, x); top = Math.min(top, y); bottom = Math.max(bottom, y);
        }
    }
    const k = canvas.clientWidth / width;
    return { width: (right - left + 1) * k, height: (bottom - top + 1) * k };
}"""

# The box around the pixels of one colour on a page's canvas, in CSS pixels, and how many they are.
COLOURED = """([page, r, g, b]) => {
    const canvas = document.querySelector(`.ed-page[data-page="${page}"] canvas`);
    const { width, height } = canvas;
    const data = canvas.getContext('2d').getImageData(0, 0, width, height).data;
    let left = width, top = height, right = 0, bottom = 0, count = 0;
    for (let y = 0; y < height; y += 1) for (let x = 0; x < width; x += 1) {
        const at = (y * width + x) * 4;
        if (Math.abs(data[at] - r) < 4 && Math.abs(data[at + 1] - g) < 4 && Math.abs(data[at + 2] - b) < 4) {
            count += 1;
            left = Math.min(left, x); right = Math.max(right, x); top = Math.min(top, y); bottom = Math.max(bottom, y);
        }
    }
    const k = canvas.clientWidth / width;
    return { count, width: (right - left + 1) * k, height: (bottom - top + 1) * k };
}"""

# How many pixels have ink in the bottom half inch of a page's canvas.
FOOT = """(page) => {
    const canvas = document.querySelector(`.ed-page[data-page="${page}"] canvas`);
    const { width, height } = canvas;
    const from = Math.round(height * (1 - 60 / 842));
    const data = canvas.getContext('2d').getImageData(0, from, width, height - from).data;
    let count = 0;
    for (let at = 0; at < data.length; at += 4) count += data[at] < 200 ? 1 : 0;
    return count;
}"""

checks = 0


def check(what, ok, got=None):
    global checks
    checks += 1
    if not ok:
        raise SystemExit(f'FAILED: {what}: {got!r}')


def bar_checks(browser, url):
    faults = []
    element = "document.querySelector('ed-editor')"
    # The ready bar of buttons: it stands over the pages, runs commands without taking the keys
    # away, lights with what the caret's place has, and greys what would do nothing.
    barred = browser.new_page(viewport={'width': 1100, 'height': 700})
    barred.on('console', lambda m: faults.append(m.text) if m.type == 'error' else None)
    barred.on('pageerror', lambda e: faults.append(str(e)))
    barred.goto(url.replace('index.html', 'element.html?toolbar'))
    barred.wait_for_function("window.heard.includes('ready')")
    settle = "new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done)))"
    state = """(names) => {
        const bar = document.querySelector('ed-editor .ed-bar');
        return names.map((name) => {
            const item = bar.querySelector(`[data-item="${name}"]`);
            return item.tagName === 'SELECT' ? item.value : item.disabled ? 'off' : item.getAttribute('aria-pressed') ?? 'plain';
        });
    }"""
    first = barred.evaluate(f"(async () => {{ await {settle}; const bar = document.querySelector('ed-editor .ed-bar'); return [bar.dir, bar.getAttribute('role'), bar.querySelectorAll('[data-item]').length, bar.querySelectorAll('.ed-gap').length, bar.querySelector('[data-item=bold]').getAttribute('aria-label'), bar.getBoundingClientRect().bottom <= document.querySelector('ed-editor canvas').getBoundingClientRect().top + 1]; }})()")
    before = barred.evaluate(state, ['undo', 'redo', 'bold', 'block'])
    barred.evaluate(f"{element}.view.focus()")
    barred.keyboard.type('Bar')
    barred.keyboard.press('ControlOrMeta+a')
    barred.click('.ed-bar [data-item=bold]')
    barred.keyboard.press('End')
    barred.keyboard.type('!')
    barred.select_option('.ed-bar [data-item=block]', '1')
    barred.evaluate(settle)
    after = barred.evaluate(state, ['undo', 'redo', 'bold', 'italic', 'block'])
    made = barred.evaluate(f"[{element}.view.ask('blocks').map((block) => block.text), {element}.view.look().props.bold, {element}.view.look().attrs.level]")
    check('the ready bar stands over the pages, runs commands, keeps the keys and lights what is on', first == ['rtl', 'toolbar', 36, 6, 'خط عريض', True] and before == ['off', 'off', 'false', '0'] and after == ['plain', 'off', 'true', 'false', '1'] and made == [['Bar!'], True, 1], (first, before, after, made))
    barred.click('.ed-bar [data-item=undo]')
    barred.evaluate(settle)
    back = barred.evaluate(state, ['redo', 'block'])
    barred.evaluate(f"(() => {{ const editor = {element}; editor.view.setEditable(false); }})()")
    barred.evaluate(settle)
    read = barred.evaluate(state, ['bold', 'undo', 'table'])
    barred.evaluate(f"(() => {{ const editor = {element}; editor.view.setEditable(true); editor.bar.refresh(); }})()")
    check('undo by the bar lights redo; a document to read only greys the whole bar', back == ['plain', '0'] and read == ['off', 'off', 'off'], (back, read))
    own = barred.evaluate(f"""(async () => {{
        const {{ toolbar }} = await import('./toolbar.js');
        const editor = {element};
        const home = document.createElement('div');
        home.lang = 'en';
        document.body.prepend(home);
        let ran = 0;
        const bar = toolbar(editor.view, home, {{
            items: ['italic', '|', {{ name: 'stamp', label: 'Stamp', run: () => {{ ran += 1; }}, on: () => ran > 0 }}],
            words: {{ italic: 'Slanted' }},
        }});
        bar.element.querySelector('[data-item=stamp]').click();
        bar.refresh();
        const told = [bar.element.dir, bar.element.querySelector('[data-item=italic]').getAttribute('aria-label'), bar.element.querySelector('[data-item=stamp]').textContent, bar.element.querySelector('[data-item=stamp]').getAttribute('aria-pressed'), ran];
        bar.destroy();
        let refused = '';
        try {{ toolbar(editor.view, home, {{ items: ['no-such'] }}); }} catch (reason) {{ refused = reason.message; }}
        return [told, home.childElementCount, refused];
    }})()""")
    check('a bar of chosen items takes an item of the application and other words; an unknown name is refused', own == [['ltr', 'Slanted', 'Stamp', 'true', 1], 0, 'the toolbar knows no item named no-such'] and not faults, (own, faults))
    some = browser.new_page(viewport={'width': 900, 'height': 700})
    some.goto(url.replace('index.html', 'element.html?toolbar=bold%20italic%20%7C%20undo'))
    some.wait_for_function("window.heard.includes('ready')")
    few = some.evaluate("[...document.querySelectorAll('ed-editor .ed-bar > *')].map((item) => item.dataset.item ?? '|')")
    check('the element takes the names of the items its bar should hold', few == ['bold', 'italic', '|', 'undo'], few)
    # A language said with its country is the language: Arabic from the right, English from the left.
    spoken = some.evaluate(f"""(async () => {{
        const {{ toolbar }} = await import('./toolbar.js');
        const home = document.createElement('div');
        document.body.append(home);
        const told = ['ar-SA', 'en-US', 'fr'].map((lang) => {{
            const bar = toolbar({element}.view, home, {{ items: ['bold'], lang }});
            const found = [bar.element.dir, bar.element.querySelector('[data-item=bold]').getAttribute('aria-label')];
            bar.destroy();
            return found;
        }});
        home.remove();
        return told;
    }})()""")
    check('a language said with its country is that language, and one the bar has no words in is Arabic', spoken == [['rtl', 'خط عريض'], ['ltr', 'Bold'], ['rtl', 'خط عريض']], spoken)
    # Signs typed around words give them a look, and a key strikes text through.
    some.evaluate(f"{element}.view.focus()")
    some.keyboard.type('**bo** ')
    plain_after = some.evaluate(f"{element}.view.look().props.bold ?? null")
    some.keyboard.press('ControlOrMeta+Shift+S')
    some.keyboard.type('x')
    some.keyboard.press('Shift+ArrowLeft')
    struck = some.evaluate(f"[{element}.view.ask('blocks').map((block) => block.text), {element}.view.look().props.strike ?? null]")
    some.keyboard.press('Home')
    some.keyboard.press('Shift+ArrowRight')
    bold = some.evaluate(f"{element}.view.look().props.bold ?? null")
    whole = some.evaluate(f"[{element}.view.text(), {element}.view.html()]")
    check('the whole document is told as words and as HTML', whole[0] == 'bo x' and '<b>bo</b>' in whole[1] and '<s>x</s>' in whole[1], whole)
    check('signs typed around words make them bold, and a key strikes text through', plain_after is None and struck == [['bo x'], True] and bold is True, (plain_after, struck, bold))


def narrow_bar_checks(browser, url):
    """On a screen as narrow as a telephone's the bar is one row drawn through sideways, and its boxes are whole."""
    faults = []
    page = browser.new_page(viewport={'width': 390, 'height': 760})
    page.on('console', lambda m: faults.append(m.text) if m.type == 'error' else None)
    page.on('pageerror', lambda e: faults.append(str(e)))
    page.goto(url.replace('index.html', 'element.html?toolbar'))
    page.wait_for_function("window.heard.includes('ready')")
    page.wait_for_timeout(200)
    row = page.evaluate("""(() => {
        const bar = document.querySelector('.ed-bar');
        return [bar.classList.contains('ed-bar-row'), bar.offsetHeight < 60, bar.scrollWidth > bar.clientWidth + 100, document.documentElement.scrollWidth <= innerWidth];
    })()""")
    # A box of the bar is whole inside the window, though the bar itself is cut where the window ends.
    page.evaluate("document.querySelector('.ed-bar [data-item=color]').scrollIntoView({ inline: 'center' })")
    page.click('.ed-bar [data-item=color]')
    box = page.evaluate("""(() => {
        const box = document.querySelector('.ed-bar-colors').getBoundingClientRect();
        const bar = document.querySelector('.ed-bar').getBoundingClientRect();
        const top = document.elementFromPoint(box.left + box.width / 2, box.top + box.height / 2);
        return [box.left >= 0, box.right <= innerWidth, box.top >= bar.bottom - 8, box.height > 40, Boolean(top?.closest('.ed-bar-colors'))];
    })()""")
    page.keyboard.press('Escape')
    # Wide again, it is rows as before.
    page.set_viewport_size({'width': 1100, 'height': 760})
    try:
        page.wait_for_function("!document.querySelector('.ed-bar').classList.contains('ed-bar-row')", timeout=3000)
    except Exception:
        pass
    wide = page.evaluate("document.querySelector('.ed-bar').classList.contains('ed-bar-row')")
    check('on a narrow screen the bar is one row drawn through sideways, its boxes whole in the window; wide, it is rows',
          row == [True, True, True, True] and box == [True, True, True, True, True] and wide is False, (row, box, wide))
    check('the narrow bar raises no fault', not faults, faults)
    page.close()


def more_bar_checks(browser, url):
    """A bar kept to one row puts what has no room behind a button at its end, in a box where it all works as in the bar."""
    faults = []
    page = browser.new_page(viewport={'width': 560, 'height': 760})
    page.on('console', lambda m: faults.append(m.text) if m.type == 'error' else None)
    page.on('pageerror', lambda e: faults.append(str(e)))
    page.goto(url.replace('index.html', 'element.html?toolbar&rows=one'))
    page.wait_for_function("window.heard.includes('ready')")
    page.wait_for_timeout(200)
    element = "document.querySelector('ed-editor')"
    told = """(async () => {
        const { STANDARD } = await import('./toolbar.js');
        const bar = document.querySelector('.ed-bar');
        const more = bar.querySelector('[data-more]');
        const panel = bar.querySelector('.ed-bar-more');
        const names = (of) => [...of.children].filter((one) => one.matches('[data-item],.ed-gap')).map((one) => one.dataset.item ?? '|');
        const [inBar, behind] = [names(bar), names(panel)];
        const box = panel.getBoundingClientRect();
        const at = more.getBoundingClientRect();
        return {
            row: bar.offsetHeight < 60 && bar.scrollWidth <= bar.clientWidth && document.documentElement.scrollWidth <= innerWidth,
            button: getComputedStyle(more).display !== 'none' && at.left >= 0 && at.right <= innerWidth,
            title: more.getAttribute('aria-label'), expanded: more.getAttribute('aria-expanded'),
            inBar: inBar.length, behind: behind.length, tools: panel.querySelectorAll('[data-item]').length, whole: JSON.stringify([...inBar, ...behind]) === JSON.stringify(STANDARD),
            open: getComputedStyle(panel).display !== 'none',
            inside: box.left >= 0 && box.right <= innerWidth && box.bottom <= innerHeight && box.top >= bar.getBoundingClientRect().bottom - 8,
            edges: [Math.round(box.left - at.left), Math.round(box.right - at.right)],
            stops: bar.querySelectorAll('[tabindex="0"]').length,
        };
    })()"""
    first = page.evaluate(told)
    check('a bar kept to one row is one row whole in the window, with what has no room behind a named button, in order',
          first['row'] and first['button'] and first['title'] == 'باقي أدوات التنسيق' and first['expanded'] == 'false' and first['inBar'] > 3
          and first['behind'] > 10 and first['whole'] and not first['open'] and first['stops'] == 1, first)
    page.evaluate(f"{element}.view.focus()")
    page.keyboard.type('More')
    page.click('.ed-bar [data-more]')
    opened = page.evaluate(told)
    # A button, a list, a colour and a file's box behind the button do what they do in the bar.
    page.click('.ed-bar-more [data-item=bullets]')
    page.keyboard.type('!')
    page.select_option('.ed-bar-more [data-item=line]', '1500')
    page.keyboard.press('ControlOrMeta+a')
    page.click('.ed-bar-more [data-item=color]')
    swatches = page.evaluate("(() => { const box = document.querySelector('.ed-bar-more .ed-bar-colors')?.getBoundingClientRect(); return Boolean(box) && box.left >= 0 && box.right <= innerWidth && box.height > 40; })()")
    page.click('.ed-bar-colors [data-color="#ff0000"]')
    with page.expect_file_chooser(timeout=3000) as chooser:
        page.click('.ed-bar-more [data-item=picture]')
    page.evaluate("new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done)))")
    did = page.evaluate(f"""(() => {{
        const view = {element}.view;
        const look = view.look();
        const panel = document.querySelector('.ed-bar-more');
        return [view.ask('blocks').map((block) => block.text), look.attrs.list, look.attrs['line-of-size'], look.props.color,
            panel.querySelector('[data-item=bullets]').getAttribute('aria-pressed'), panel.querySelector('[data-item=line]').value,
            getComputedStyle(panel).display !== 'none', view.focused];
    }})()""")
    check('the box of the rest stands under its button inside the window, and what it holds works and lights as in the bar',
          opened['open'] and opened['inside'] and opened['expanded'] == 'true' and opened['edges'][0] == 0 and swatches and chooser.value is not None
          and did == [['More!'], 'bullet', 1500, 0xFF0000FF, 'true', '1500', True, True], (opened, swatches, did))
    # Escape closes it, and so does a press anywhere else.
    page.keyboard.press('Escape')
    escaped = page.evaluate(told)['open']
    page.click('.ed-bar [data-more]')
    again = page.evaluate(told)['open']
    canvas = page.locator('.ed-page canvas').first.bounding_box()
    page.mouse.click(canvas['x'] + canvas['width'] / 2, canvas['y'] + 300)
    pressed = page.evaluate(told)['open']
    check('Escape closes the box of the rest, and a press outside it', [escaped, again, pressed] == [False, True, False], (escaped, again, pressed))
    # From the keys: the bar is one stop; End goes to the button, Enter opens its box and goes in,
    # the arrows walk what it holds, Escape closes it and is back on the button.
    held = "(() => { const on = document.activeElement; return on?.dataset.item ?? (on?.hasAttribute('data-more') ? 'more' : on?.tagName); })()"
    page.evaluate("document.querySelector('.ed-bar [tabindex=\"0\"]').focus()")
    page.keyboard.press('End')
    at_end = page.evaluate(held)
    page.keyboard.press('Enter')
    inside = page.evaluate(f"[{held}, document.activeElement.closest('.ed-bar-more') !== null, getComputedStyle(document.querySelector('.ed-bar-more')).display !== 'none']")
    page.keyboard.press('ArrowLeft')
    walked = page.evaluate(f"[{held}, document.activeElement.closest('.ed-bar-more') !== null]")
    page.keyboard.press('ArrowRight')
    page.keyboard.press('ArrowRight')
    back = page.evaluate(held)
    page.keyboard.press('Escape')
    closed = page.evaluate(f"[{held}, getComputedStyle(document.querySelector('.ed-bar-more')).display !== 'none', document.querySelectorAll('.ed-bar [tabindex=\"0\"]').length]")
    check('the keys reach the button of the rest, open its box, walk it and close it, and the bar stays one stop',
          at_end == 'more' and inside[1:] == [True, True] and walked[1] is True and walked[0] != inside[0] and back == 'more' and closed == ['more', False, 1],
          (at_end, inside, walked, back, closed))
    # Wider, more of the bar has room; wide enough, all of it, and the button goes.
    page.set_viewport_size({'width': 900, 'height': 760})
    page.wait_for_function(f"document.querySelectorAll('.ed-bar-more [data-item]').length < {first['tools']}", timeout=3000)
    wider = page.evaluate(told)
    page.set_viewport_size({'width': 1700, 'height': 760})
    page.wait_for_function("document.querySelectorAll('.ed-bar-more [data-item]').length === 0", timeout=3000)
    widest = page.evaluate(told)
    page.set_viewport_size({'width': 560, 'height': 760})
    page.wait_for_function(f"document.querySelectorAll('.ed-bar-more [data-item]').length === {first['tools']}", timeout=3000)
    narrow = page.evaluate(told)
    check('the bar follows the window: wider, fewer items stand behind the button; with room for all, none and no button',
          wider['row'] and wider['whole'] and 0 < wider['behind'] < first['behind'] and widest['behind'] == 0 and not widest['button'] and widest['whole']
          and narrow['row'] and narrow['whole'] and narrow['button'], (wider, widest, narrow))
    check('the bar of one row raises no fault', not faults, faults)
    page.close()
    # In a page read from the left the button is at the right, and its box inside the window still.
    left = browser.new_page(viewport={'width': 560, 'height': 760})
    left.goto(url.replace('index.html', 'element.html?toolbar&rows=one&lang=en'))
    left.wait_for_function("window.heard.includes('ready')")
    left.wait_for_timeout(200)
    left.click('.ed-bar [data-more]')
    english = left.evaluate(told)
    check('read from the left, the box of the rest is inside the window under its button, named in English',
          english['open'] and english['inside'] and english['edges'][1] == 0 and english['title'] == 'More formatting tools' and english['row'], english)
    left.close()


def table_bar_checks(browser, url):
    """The table the caret is in has a small bar over it that does what the list at the other button does there."""
    faults = []
    page = browser.new_page(viewport={'width': 1100, 'height': 800})
    page.on('console', lambda m: faults.append(m.text) if m.type == 'error' else None)
    page.on('pageerror', lambda e: faults.append(str(e)))
    page.goto(url.replace('index.html', 'element.html?toolbar&menus'))
    page.wait_for_function("window.heard.includes('ready')")
    element = "document.querySelector('ed-editor')"
    settle = "new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done)))"
    page.evaluate(f"{element}.view.focus()")
    page.keyboard.type('Before')
    none = page.evaluate("document.querySelector('.ed-at-table') === null")
    page.evaluate(f"{element}.view.run('insert-table', {{ rows: 3, cols: 3 }})")
    page.keyboard.type('cell')
    # The bar's box and the table's in the window, what the bar holds, and the table as its cells tell it.
    told = f"""(async () => {{
        await {settle};
        const view = {element}.view;
        const bar = document.querySelector('.ed-at-table');
        const cells = view.cellsOn(view.state.caret?.page ?? 0);
        const boxes = cells.map((cell) => view.boxOf(cell));
        const table = boxes.length ? {{ left: Math.min(...boxes.map((box) => box.left)), top: Math.min(...boxes.map((box) => box.top)),
            right: Math.max(...boxes.map((box) => box.left + box.width)), bottom: Math.max(...boxes.map((box) => box.top + box.height)) }} : null;
        const at = bar?.getBoundingClientRect();
        const host = view.host.getBoundingClientRect();
        const state = (name) => {{ const item = bar?.querySelector(`[data-item="${{name}}"]`); return !item ? null : item.disabled ? 'off' : item.getAttribute('aria-pressed') ?? 'plain'; }};
        const first = cells.find((cell) => cell.row === 0 && cell.col === 0);
        const second = cells.find((cell) => cell.row === 0 && cell.col === 1);
        return {{
            shown: Boolean(bar),
            items: bar ? [...bar.querySelectorAll('.ed-bar > *')].map((item) => item.dataset.item ?? '|') : [],
            over: Boolean(at && table) && at.bottom <= table.top + 1,
            upright: Boolean(bar?.classList.contains('ed-upright')),
            beside: at && table ? [at.right <= table.left + 1, at.left >= table.right - 1] : null,
            clear: Boolean(at) && !view.ask('blocks').some((block) => {{
                // A line of text outside the table, across the text's column: the bar must not stand on it.
                const page = view.boxOf({{ page: block.page, x: 0, y: 0 }});
                const sheet = view.sheet;
                const [from, to] = [page.left + (sheet.rtl ? sheet.end : sheet.start) * view.scale, page.left + (sheet.width - (sheet.rtl ? sheet.start : sheet.end)) * view.scale];
                const line = view.boxOf(view.aim(block.page, block.x, block.y + 64) ?? block);
                const inTable = cells.some((cell) => cell.y <= block.y && block.y < cell.y + cell.height && cell.x <= block.x && block.x <= cell.x + cell.width);
                return line && !inTable && line.top < at.bottom && line.top + line.height > at.top && at.left < to && at.right > from;
            }}),
            under: Boolean(at && table) && at.top >= table.bottom - 1,
            sides: at && table ? [Math.round(at.left - table.left), Math.round(at.right - table.right)] : null,
            seen: Boolean(at) && at.top >= host.top && at.bottom <= host.bottom && at.left >= host.left && at.right <= host.right,
            rows: new Set(cells.map((cell) => cell.row)).size, cols: new Set(cells.map((cell) => cell.col)).size, count: cells.length,
            fromRight: first && second ? second.x < first.x : null,
            turned: bar ? [bar.classList.contains('ed-from-right'), getComputedStyle(bar.querySelector('[data-item="add-column"] svg')).transform !== 'none'] : null,
            merge: state('merge-cells'), split: state('split-cell'), title: state('title-row'),
            titled: cells.filter((cell) => cell.row === 0 && cell.fill === 0xf5f5f5ff).length,
            caret: view.state.caret, focused: view.focused, inTable: view.can('delete-table'), text: view.before(),
            words: bar ? ['add-row-above', 'add-column-before', 'delete-table'].map((name) => bar.querySelector(`[data-item="${{name}}"]`).getAttribute('aria-label')) : [],
        }};
    }})()"""
    press = lambda name: page.click(f'.ed-at-table [data-item="{name}"]')
    first = page.evaluate(told)
    names = ['add-row-above', 'add-row', 'add-column-before', 'add-column', '|', 'delete-row', 'delete-column', '|', 'merge-cells', 'split-cell', 'title-row', '|', 'delete-table']
    check('the table the caret is in has a bar; with a line of text just above it, upright in the margin at the side the table ends at, on no text, with the list\'s words',
          none and first['shown'] and first['items'] == names and first['upright'] and first['beside'] == [True, False] and first['clear'] and first['seen'] and first['fromRight'] is True
          and first['words'] == ['صف جديد فوق هذا الصف', 'عمود جديد قبل هذا العمود', 'حذف الجدول'] and [first['rows'], first['cols']] == [3, 3], first)
    # Each button does its command and leaves the caret, and the keys, in the table.
    sizes = []
    for name in ['add-row', 'add-row-above', 'add-column', 'add-column-before', 'delete-row', 'delete-column']:
        press(name)
        now = page.evaluate(told)
        sizes.append([now['rows'], now['cols'], now['shown'], now['focused'], now['inTable']])
    page.keyboard.type('!')
    kept = page.evaluate(told)
    check('rows and columns are made and taken away by the bar, and the caret and the keys stay in the table',
          sizes == [[4, 3, True, True, True], [5, 3, True, True, True], [5, 4, True, True, True], [5, 5, True, True, True], [4, 5, True, True, True], [4, 4, True, True, True]]
          and kept['inTable'] and kept['text'].endswith('!'), (sizes, kept))
    # A column before the caret's comes on the side the table starts at, and the sign says so:
    # turned in a table that starts at the right, as it is in one that starts at the left.
    page.evaluate(f"{element}.view.run('add-row')")
    before = page.evaluate(told)
    press('add-column-before')
    after = page.evaluate(told)
    moved = after['caret']['x'] - before['caret']['x']
    page.evaluate(f"{element}.view.run('set-table-side', {{ value: 'other' }})")
    other = page.evaluate(told)
    press('add-column-before')
    other_after = page.evaluate(told)
    moved_other = other_after['caret']['x'] - other['caret']['x']
    page.evaluate(f"{element}.view.run('set-table-side', {{}})")
    check('a column before the caret\'s is put on the side the table starts at, and the sign of the button turns with the table',
          before['turned'] == [True, True] and moved < 0 and other['fromRight'] is False and other['turned'] == [False, False] and other['beside'] == [False, True]
          and moved_other > 0 and other['clear'], (before['turned'], moved, other, moved_other))
    # Cells are made one where several are picked and one is made cells again; the first row is made titles and plain again.
    plain = [kept['merge'], kept['split'], kept['title'], kept['titled']]
    page.evaluate(f"{element}.view.run('pick-row')")
    picked = page.evaluate(told)
    press('merge-cells')
    merged = page.evaluate(told)
    press('split-cell')
    split = page.evaluate(told)
    press('title-row')
    titled = page.evaluate(told)
    press('title-row')
    untitled = page.evaluate(told)
    check('the bar merges picked cells and splits them again, and makes the first row titles and plain again, lit while it is',
          plain == ['off', 'off', 'false', 0] and picked['merge'] == 'plain' and merged['count'] < picked['count'] and merged['split'] == 'plain'
          and split['count'] == picked['count'] and titled['title'] == 'true' and titled['titled'] == titled['cols'] and untitled['title'] == 'false'
          and untitled['titled'] == 0 and untitled['inTable'], (plain, picked['merge'], merged['count'], merged['split'], split['count'], titled['title'], titled['titled'], untitled['title']))
    # It follows the size the pages are shown at, and the window as it is scrolled.
    page.evaluate(f"{element}.view.setZoom(1.5)")
    large = page.evaluate(told)
    page.evaluate(f"{element}.view.setZoom(1)")
    for _ in range(30):
        page.evaluate(f"{element}.view.run('add-row')")
    page.evaluate(f"(() => {{ const view = {element}.view; view.host.scrollTop += 320; }})()")
    page.wait_for_timeout(100)
    scrolled = page.evaluate(told)
    check('the bar follows the size of the pages, and stays in the window when the table\'s top is scrolled out of it',
          large['shown'] and large['seen'] and scrolled['shown'] and scrolled['seen'] and scrolled['clear'], (large, scrolled))
    # It goes when the caret leaves the table, and where the document is only read.
    page.evaluate(f"{element}.view.host.scrollTop = 0")
    page.keyboard.press('ControlOrMeta+Home')
    left = page.evaluate(told)
    page.keyboard.press('ArrowDown')
    back = page.evaluate(told)
    page.evaluate(f"{element}.view.setEditable(false)")
    read = page.evaluate(told)
    page.evaluate(f"{element}.view.setEditable(true)")
    written = page.evaluate(told)
    # And it is a part of the menus that is left out by a word.
    without = page.evaluate(f"""(async () => {{
        const {{ menus }} = await import('./menus.js');
        const editor = {element};
        editor.menus.destroy();
        const gone = document.querySelector('.ed-at-table') === null;
        editor.menus = menus(editor.view, {{ table: false }});
        editor.view.run('add-row');
        await {settle};
        return [gone, document.querySelector('.ed-at-table') === null, editor.view.can('delete-table')];
    }})()""")
    check('the bar goes when the caret leaves the table and in a document only read, and `table: false` leaves it out',
          [left['shown'], left['inTable'], back['shown'], back['inTable'], read['shown'], written['shown']] == [False, False, True, True, False, True]
          and without == [True, True, True], (left['shown'], back['shown'], read['shown'], written['shown'], without))
    # The table taken away by its button takes the bar with it.
    page.evaluate(f"""(async () => {{ const {{ menus }} = await import('./menus.js'); const editor = {element}; editor.menus.destroy(); editor.menus = menus(editor.view, {{}}); editor.view.run('add-row'); }})()""")
    page.evaluate(settle)
    press('delete-table')
    gone = page.evaluate(told)
    check('the bar takes the table away, and goes with it', gone['count'] == 0 and not gone['shown'] and gone['focused'] and not faults, (gone, faults))
    # A table with room enough above it, free of text: the bar stands there, over its top edge, flat.
    page.evaluate(f"{element}.view.focus()")
    page.keyboard.press('ControlOrMeta+a')
    page.keyboard.press('Delete')
    page.keyboard.type('Before')
    page.evaluate(f"{element}.view.run('insert-table', {{ rows: 2, cols: 2 }})")
    page.evaluate(f"{element}.view.run('set-table-room', {{ before: 60 * 64 }})")
    top = page.evaluate(told)
    check('over a table with free room above it the bar stands flat on its top edge, from the side the table starts at, on no text',
          top['shown'] and top['over'] and not top['upright'] and top['sides'][1] == 0 and top['clear'] and top['seen'] and not faults, (top, faults))
    page.close()


def tip_checks(browser, url):
    """A button of the shell says what it is in a tip of the editor's, with its keys; or by the browser's own; or as the application shows it."""
    faults = []
    page = browser.new_page(viewport={'width': 1100, 'height': 800})
    page.on('pageerror', lambda e: faults.append(str(e)))
    page.goto(url.replace('index.html', 'element.html?toolbar&menus'))
    page.wait_for_function("window.heard.includes('ready')")
    page.evaluate("document.querySelector('ed-editor').view.focus()")
    bold = page.locator('ed-editor .ed-bar [data-item=bold]').first
    told = "(() => { const tip = document.querySelector('.ed-tip'); const bold = document.querySelector('ed-editor .ed-bar [data-item=bold]'); return [tip?.textContent ?? null, tip?.querySelector('kbd')?.textContent ?? null, bold.hasAttribute('title'), bold.getAttribute('aria-label')]; })()"
    bold.hover()
    page.wait_for_timeout(700)
    shown = page.evaluate(told)
    page.mouse.move(2, 400)
    gone = page.evaluate("document.querySelector('.ed-tip') === null")
    # The browser's own, by `view.tooltips = false`: the bar made again says it by `title`.
    native = page.evaluate("""(async () => {
        const { toolbar } = await import('./toolbar.js');
        const editor = document.querySelector('ed-editor');
        editor.view.tooltips = false;
        const host = document.createElement('div');
        document.body.prepend(host);
        const bar = toolbar(editor.view, host, { items: ['bold'] });
        const said = host.querySelector('[data-item=bold]').title;
        bar.destroy(); host.remove();
        return said;
    })()""")
    # The application's: called with the element, the words and the keys, and with null when it is to go.
    page.evaluate("""(async () => {
        const { toolbar } = await import('./toolbar.js');
        const editor = document.querySelector('ed-editor');
        window.tipped = [];
        editor.view.tooltips = (element, words, keys) => window.tipped.push([element.dataset.item, words, keys ?? null]);
        const host = document.createElement('div');
        host.id = 'own';
        document.body.prepend(host);
        window.ownBar = toolbar(editor.view, host, { items: ['italic'] });
    })()""")
    page.hover('#own [data-item=italic]')
    page.wait_for_timeout(700)
    page.mouse.move(2, 400)
    own = page.evaluate("[window.tipped, document.querySelector('.ed-tip') === null]")
    check('a button says what it is in a tip with its keys, by the browser where asked, or as the application shows it',
          shown[0] is not None and shown[0].startswith(shown[3]) and shown[1] is not None and 'B' in shown[1] and shown[2] is False and gone
          and native.startswith(shown[3]) and 'B' in native and own[1] and len(own[0]) == 2 and own[0][0][0] == 'italic' and 'I' in own[0][0][2] and own[0][1][1] is None and not faults,
          (shown, gone, native, own, faults))
    page.close()


def theme_checks(browser, url):
    """An application's items in the bar over picked text say what they are in a tip; the small bars, the lists and the find bar are laid out by CSS variables; the element tells when the size the pages are shown at changes."""
    faults = []
    page = browser.new_page(viewport={'width': 1100, 'height': 800})
    page.on('pageerror', lambda e: faults.append(str(e)))
    page.goto(url.replace('index.html', 'element.html?menus'))
    page.wait_for_function("window.heard.includes('ready')")
    element = "document.querySelector('ed-editor')"
    page.evaluate(f"""(async () => {{
        const {{ menus }} = await import('./menus.js');
        const editor = {element};
        editor.style.cssText = '--ed-float-pad: 9px 11px; --ed-float-radius: 13px; --ed-list-item-height: 40px; --ed-list-icon-size: 22px; --ed-list-radius: 3px; --ed-find-item-height: 34px; --ed-find-radius: 2px';
        editor.menus.destroy();
        editor.menus = menus(editor.view, {{ picked: ['bold', {{ name: 'mine', label: 'Mine', glyph: 'M', keys: 'Mod+M', run: () => {{}} }}] }});
        window.zooms = [];
        editor.addEventListener('zoom', (event) => window.zooms.push(event.detail.zoom));
        editor.view.focus();
    }})()""")
    page.keyboard.type('Some words here')
    box = page.evaluate(f"(() => {{ const view = {element}.view; const b = view.boxOf(view.ask('blocks')[0]); return [b.left, b.top + 8]; }})()")
    page.mouse.move(box[0] + 2, box[1])
    page.mouse.down()
    page.mouse.move(box[0] + 80, box[1], steps=4)
    page.mouse.up()
    page.wait_for_timeout(100)
    bubble = page.evaluate("""(() => { const bar = document.querySelector('.ed-float .ed-bar'); const mine = bar?.querySelector('[data-item=mine]'); if (!bar) return null; const s = getComputedStyle(bar);
        return [s.paddingTop, s.paddingLeft, s.borderTopLeftRadius, mine.hasAttribute('title'), mine.dataset.tip, Boolean(mine.dataset.tipKeys)]; })()""")
    page.keyboard.press('End')
    page.keyboard.press('Enter')
    page.keyboard.type('/')
    page.wait_for_timeout(50)
    listed = page.evaluate("""(() => { const list = document.querySelector('.ed-list'); const item = list?.querySelector('button'); const icon = list?.querySelector('.ed-list-icon');
        return list && [Math.round(item.getBoundingClientRect().height), Math.round(icon.getBoundingClientRect().width), getComputedStyle(list).borderTopLeftRadius]; })()""")
    page.keyboard.press('Escape')
    found = page.evaluate(f"""(async () => {{ const {{ finder }} = await import('./find.js'); const find = finder({element}.view, {{}}); find.open();
        const bar = find.element; const button = bar.querySelector('button');
        const said = [Math.round(button.getBoundingClientRect().height), getComputedStyle(bar).borderTopLeftRadius, button.hasAttribute('title'), Boolean(button.dataset.tip)];
        find.destroy(); return said; }})()""")
    page.evaluate(f"{element}.view.setZoom(1.5)")
    page.evaluate(f"{element}.view.setZoom(1.5)")
    page.evaluate(f"{element}.view.fitPage()")
    zooms = page.evaluate("window.zooms")
    check('an application\'s item over picked text has a tip; the small bars, the lists and the find bar are laid out by CSS variables; the element tells each new size of the pages',
          bubble == ['9px', '11px', '13px', False, 'Mine', True] and listed == [40, 22, '3px'] and found == [34, '2px', False, True]
          and len(zooms) == 2 and zooms[0] == 1.5 and zooms[1] < 1.5 and not faults, (bubble, listed, found, zooms, faults))
    page.close()


def room_checks(browser, url):
    """A block tells the box of each of its parts; a view keeps room after a block for the application, and the pages are drawn so."""
    faults = []
    page = browser.new_page(viewport={'width': 1100, 'height': 900})
    page.on('pageerror', lambda e: faults.append(str(e)))
    page.goto(url.replace('index.html', 'plain.html'))
    page.wait_for_function('window.editor !== undefined')
    told = page.evaluate("""async () => {
        const view = window.editor;
        view.run('insert-text', { text: 'First' }); view.run('split-block');
        view.run('insert-text', { text: 'words that run on '.repeat(30) }); view.run('split-block');
        view.run('insert-text', { text: 'Third' });
        await view.whenComplete();
        const blocks = () => view.ask('blocks');
        const before = blocks();
        const ink = () => { const c = document.querySelector('.ed-page canvas'); const d = c.getContext('2d').getImageData(0, 0, c.width, c.height).data; let lowest = 0;
            for (let y = 0; y < c.height; y += 1) for (let x = 0; x < c.width; x += 4) { const i = (y * c.width + x) * 4; if (d[i] < 200) lowest = y; } return lowest; };
        const drawn = ink();
        const changed = view.keepRoomAfter(before[0].id, 60 * 64);
        await view.whenComplete();
        await new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done)));
        const after = blocks();
        const lower = ink();
        const again = view.keepRoomAfter(before[0].id, 60 * 64);
        const rooms = view.roomsAfter();
        view.keepRoomAfter(before[0].id, 0);
        await view.whenComplete();
        return { frames: before.map((b) => b.frames.length), tall: before[1].frames[0].height > before[0].frames[0].height * 3,
            moved: after[1].frames[0].y - before[1].frames[0].y, third: after[2].y - before[2].y, kept: after[0].frames[0].y === before[0].frames[0].y,
            changed, again, rooms: Object.values(rooms), drawn: lower > drawn, back: blocks()[1].frames[0].y === before[1].frames[0].y, text: view.text() };
    }""")
    check('a block tells the box of each of its parts, and a view keeps room after a block, drawn so, that the document knows nothing of',
          told['frames'] == [1, 1, 1] and told['tall'] and told['moved'] == 60 * 64 and told['third'] == 60 * 64 and told['kept'] and told['changed'] is True
          and told['again'] is False and told['rooms'] == [60 * 64] and told['drawn'] and told['back'] and not faults, (told, faults))
    page.close()


def round_three_checks(browser, url):
    """Lists say what opened them and may show grey what cannot be done; the `/` list holds groups under headings and is searched through; grips are as large as the page's CSS says and stay out of cells; a field picked whole is not coloured as picked text; what is carried is shown faint; room kept after a block follows the size of the pages."""
    faults = []
    page = browser.new_page(viewport={'width': 1100, 'height': 800})
    page.on('pageerror', lambda e: faults.append(str(e)))
    page.goto(url.replace('index.html', 'element.html?menus'))
    page.wait_for_function("window.heard.includes('ready')")
    element = "document.querySelector('ed-editor')"
    view = f"{element}.view"
    page.evaluate(f"""(async () => {{
        const {{ menus, SLASH }} = await import('./menus.js');
        const editor = {element};
        editor.menus.destroy();
        window.ran = [];
        editor.menus = menus(editor.view, {{ greyed: true, slash: [{{ heading: 'Insert' }}, 'paragraph', 'table', {{ name: 'vars', label: 'Variables', items: [{{ heading: 'Parties' }}, {{ name: 'party', label: 'Party name', run: () => window.ran.push('party') }}] }}] }});
        editor.style.cssText = '--ed-grip-width: 28px; --ed-grip-height: 28px; --ed-plus-width: 28px; --ed-plus-height: 28px; --ed-table-grip-size: 16px; --ed-table-grip-icon-size: 10px';
        editor.view.focus();
    }})()""")
    page.keyboard.type('Before')
    # The other button with nothing picked: cut and copy are there, grey; the list says it is the mouse's.
    box = page.evaluate(f"(() => {{ const v = {view}; const b = v.boxOf(v.ask('blocks')[0]); return [b.left + 4, b.top + 8]; }})()")
    page.mouse.click(box[0], box[1], button='right')
    context = page.evaluate("(() => { const list = document.querySelector('.ed-list'); return [list.dataset.list, list.classList.contains('ed-list-context'), list.dataset.depth, [...list.querySelectorAll('button')].map((b) => b.dataset.entry + (b.disabled ? ' (grey)' : ''))]; })()")
    page.keyboard.press('Escape')
    check('the list at the mouse says what opened it, and shows grey what cannot be done there where asked',
          context[:3] == ['context', True, '0'] and 'cut (grey)' in context[3] and 'copy (grey)' in context[3] and 'table-menu (grey)' in context[3], context)
    # The `/` list: groups under headings; what is typed looks inside them too.
    page.keyboard.press('End')
    page.keyboard.press('Enter')
    page.keyboard.type('/')
    slash = page.evaluate("(() => { const list = document.querySelector('.ed-list'); return [list.dataset.list, [...list.querySelectorAll('.ed-list-heading')].map((h) => h.textContent), [...list.querySelectorAll('button')].map((b) => b.dataset.entry)]; })()")
    page.keyboard.type('party')
    found = page.evaluate("[...document.querySelectorAll('.ed-list button')].map((b) => b.dataset.entry)")
    page.keyboard.press('Enter')
    ran = page.evaluate("[window.ran, " + view + ".before()]")
    check('the list at a `/` holds groups under headings, and what is typed is looked for inside them',
          slash == ['slash', ['Insert'], ['paragraph', 'table', 'vars']] and found == ['party'] and ran == [['party'], ''], (slash, found, ran))
    # The grip and the sign as large as the page says, on one pill; none in a table's cell unless asked.
    page.mouse.move(box[0] + 10, box[1])
    page.mouse.move(box[0] + 12, box[1])
    grip = page.evaluate("(() => { const g = document.querySelector('.ed-grip'), p = document.querySelector('.ed-plus'), h = document.querySelector('.ed-block-handle'); if (!g || !p || !h) return null; const [a, b, c] = [g, p, h].map((e) => e.getBoundingClientRect()); return [Math.round(a.width), Math.round(a.height), Math.round(b.width), c.left <= Math.min(a.left, b.left) && c.right >= Math.max(a.right, b.right) && c.top <= a.top && c.bottom >= a.bottom]; })()")
    page.evaluate(f"(() => {{ const v = {view}; v.run('insert-table', {{ rows: 2, cols: 2 }}); v.run('insert-text', {{ text: 'in a cell' }}); }})()")
    cell = page.evaluate(f"(() => {{ const v = {view}; const b = v.boxOf(v.ask('blocks').find((x) => x.text === 'in a cell')); return [b.left + 4, b.top + 8]; }})()")
    page.mouse.move(cell[0], cell[1])
    page.mouse.move(cell[0] + 2, cell[1])
    in_cell = page.evaluate("document.querySelector('.ed-grip')?.isConnected ?? false")
    page.evaluate(f"{view}.gripsInCells = true")
    page.mouse.move(cell[0] + 4, cell[1])
    asked = page.evaluate("document.querySelector('.ed-grip')?.isConnected ?? false")
    page.evaluate(f"{view}.gripsInCells = false")
    # The table's grips: as thick as the page says, with their sign, and their lists say whose they are.
    row = page.evaluate("(() => { const g = document.querySelector('.ed-table-grips .ed-grip-row'); const r = g.getBoundingClientRect(); return [Math.round(r.width), Math.round(g.querySelector('svg').getBoundingClientRect().width), r.left + r.width / 2, r.top + 4]; })()")
    page.mouse.click(row[2], row[3])
    row_list = page.evaluate("(() => { const list = document.querySelector('.ed-list'); return [list.dataset.list, [...list.querySelectorAll('button')].map((b) => b.dataset.entry)]; })()")
    page.click('.ed-list [data-entry=clear-cells]')
    cleared = page.evaluate(f"{view}.ask('blocks').some((b) => b.text === 'in a cell')")
    table = page.evaluate("(() => { const g = document.querySelector('.ed-table-grips .ed-grip-table').getBoundingClientRect(); return [g.left + 4, g.top + 4]; })()")
    page.mouse.click(table[0], table[1])
    page.hover('.ed-list [data-entry=table-line]')
    sub = page.evaluate("[...document.querySelectorAll('.ed-list')].map((l) => l.dataset.list + ':' + l.dataset.depth)")
    page.click('.ed-list [data-entry=table-line-red]')
    lined = page.evaluate(f"{view}.html().includes('border-color:#e03131')")
    check('grips are as large as the page says, none in a cell unless asked; the table\'s lists say whose they are, clear cells and colour the lines',
          grip == [28, 28, 28, True] and in_cell is False and asked is True and row[:2] == [16, 10] and row_list[0] == 'row-grip' and 'clear-cells' in row_list[1]
          and cleared is False and sub == ['table-grip:0', 'table-grip:1'] and lined, (grip, in_cell, asked, row, row_list, cleared, sub, lined))
    # A field picked whole is framed and not coloured as picked text; a box shown faint is lighter.
    blues = f"""(() => {{ const v = {view}; const f = v.ask('fields').find((x) => x.id === 'chip'); const c = document.querySelector(`.ed-page[data-page="${{f.page}}"] canvas`);
        const r = c.width / c.clientWidth, k = v.scale / 64 * r; const d = c.getContext('2d').getImageData((f.x - 192) * k, (f.y - 192) * k, (f.width + 384) * k, (f.height + 384) * k).data;
        let blue = 0, light = 0; for (let i = 0; i < d.length; i += 4) {{ blue += d[i + 2] > d[i] + 30 ? 1 : 0; light += d[i] + d[i + 1] + d[i + 2]; }} return [blue, Math.round(light / (d.length / 4))]; }})()"""
    page.evaluate(f"{view}.focus()")
    page.keyboard.press('ControlOrMeta+End')
    page.evaluate(f"(() => {{ const v = {view}; v.run('insert-text', {{ text: 'A ' }}); v.run('insert-field', {{ id: 'chip', name: 'Party', type: 'text', width: 90 * 64, height: 14 * 64 }}); v.run('insert-text', {{ text: ' B' }}); }})()")
    page.wait_for_timeout(100)
    plain = page.evaluate(blues)
    picked = page.evaluate(f"(async () => {{ const ok = {view}.pickField('chip'); await new Promise((d) => requestAnimationFrame(() => requestAnimationFrame(d))); return ok; }})()")
    whole = page.evaluate(blues)
    page.evaluate(f"(async () => {{ {view}.fade({view}.ask('fields').find((x) => x.id === 'chip')); }})()")
    page.wait_for_timeout(50)
    faint = page.evaluate(blues)
    page.evaluate(f"{view}.fade(null)")
    page.wait_for_timeout(50)
    again = page.evaluate(blues)
    check('a field picked whole is not coloured as picked text, and a box shown faint is lighter until it is shown again',
          picked is True and whole[0] == plain[0] and faint[1] > plain[1] + 10 and abs(again[1] - plain[1]) <= 2, (plain, picked, whole, faint, again))
    # Room kept after a block is in the document's lengths: shown larger, the room is larger with it.
    rooms = page.evaluate(f"""(async () => {{ const v = {view}; const [first, second] = v.ask('blocks');
        v.keepRoomAfter(first.id, 40 * 64); await v.whenComplete();
        const at = (zoom) => {{ v.setZoom(zoom); const [a, b] = v.ask('blocks'); return [b.frames[0].y - a.frames[0].y, v.boxOf(b.frames[0]).top - v.boxOf(a.frames[0]).top]; }};
        const one = at(1), two = at(2); v.setZoom(1); v.keepRoomAfter(first.id, 0); return [one, two]; }})()""")
    check('room kept after a block is in the document\'s lengths and grows with the size the pages are shown at',
          rooms[0][0] == rooms[1][0] and abs(rooms[1][1] - 2 * rooms[0][1]) <= 2 and not faults, (rooms, faults))
    page.close()


def grip_gap_checks(browser, url):
    """The grip beside a numbered item stands beyond its number, by `--ed-grip-gap`, from either side; the room around the pages is the application's to set."""
    faults = []
    page = browser.new_page(viewport={'width': 1100, 'height': 800})
    page.on('pageerror', lambda e: faults.append(str(e)))
    page.goto(url.replace('index.html', 'element.html?menus'))
    page.wait_for_function("window.heard.includes('ready')")
    view = "document.querySelector('ed-editor').view"
    page.evaluate(f"(() => {{ const v = {view}; v.focus(); v.run('insert-text', {{ text: 'Numbered item text' }}); v.run('toggle-list', {{ kind: 'decimal' }}); }})()")
    def pill(gap):
        page.evaluate(f"document.querySelector('ed-editor').style.setProperty('--ed-grip-gap', '{gap}px')")
        at = page.evaluate(f"(() => {{ const v = {view}; const b = v.ask('blocks')[0]; const f = v.boxOf(b.frames[0]); return [f.left, f.left + f.width, f.top + 6]; }})()")
        page.mouse.move(at[0] + 40, at[2])
        page.mouse.move(at[0] + 42, at[2])
        g = page.evaluate("(() => { const g = document.querySelector('.ed-grip').getBoundingClientRect(); return [g.left, g.right]; })()")
        return at, g
    # The ink of the line: where the number starts.
    ink = f"""(() => {{ const v = {view}; const c = document.querySelector('.ed-page canvas'); const b = v.ask('blocks')[0]; const r = c.width / c.clientWidth, k = v.scale / 64 * r;
        const d = c.getContext('2d').getImageData(0, b.y * k, c.width, b.height * k).data; let left = c.width, right = 0;
        for (let i = 0; i < d.length; i += 4) {{ if (d[i] < 120) {{ const x = (i / 4) % c.width; left = Math.min(left, x); right = Math.max(right, x); }} }}
        const box = c.getBoundingClientRect(); return [box.left + left / r, box.left + right / r]; }})()"""
    at, ltr = pill(6)
    marks = page.evaluate(ink)
    at, wide = pill(20)
    page.evaluate(f"{view}.run('set-direction', {{ value: 'rtl' }})")
    page.wait_for_timeout(100)
    at_r, rtl = pill(6)
    marks_r = page.evaluate(ink)
    check('the grip beside a numbered item stands beyond its number, by the gap the page says, from either side',
          ltr[1] <= marks[0] - 4 and abs((ltr[1] - wide[1]) - 14) <= 1 and rtl[0] >= marks_r[1] + 4, (ltr, wide, marks, rtl, marks_r))
    gaps = page.evaluate(f"""(() => {{ const v = {view}; const first = () => document.querySelector('.ed-page[data-page="0"]').getBoundingClientRect().top - v.pages.getBoundingClientRect().top;
        const before = first(); v.setGaps({{ top: 32, side: 8 }}); const after = first(); v.fitWidth(); const page = document.querySelector('.ed-page').getBoundingClientRect(); const host = v.host.getBoundingClientRect();
        v.setGaps({{ top: 16, side: 16 }}); v.setZoom(1); return [before, after, Math.round((v.host.clientWidth - page.width) / 2)]; }})()""")
    check('the room above the first page and at the sides of fitted pages is the application\'s to set',
          gaps[0] == 16 and gaps[1] == 32 and abs(gaps[2] - 8) <= 1 and not faults, (gaps, faults))
    page.close()


def round_four_checks(browser, url):
    """What is picked and the caret take the page's colours; table grips run a part of their line and the corner's has a size of its own; an entry may open a panel of the application's; fonts the document does not name are not fetched until it does."""
    faults = []
    page = browser.new_page(viewport={'width': 1100, 'height': 800})
    page.on('pageerror', lambda e: faults.append(str(e)))
    fetched = []
    page.on('request', lambda r: fetched.append(r.url) if '/fixtures/fonts/' in r.url else None)
    page.goto(url.replace('index.html', 'element.html?menus'))
    page.wait_for_function("window.heard.includes('ready')")
    element = "document.querySelector('ed-editor')"
    view = f"{element}.view"
    # Only the first family, where letters fall back to, is fetched: the document names no other.
    start = page.evaluate(f"[{view}.fontsLoaded(), Object.keys({view}.started).sort()]")
    first = [url.rsplit('/', 1)[-1] for url in fetched]
    page.evaluate(f"(() => {{ const v = {view}; v.focus(); v.run('insert-text', {{ text: 'Some words in another face' }}); v.run('pick-block', {{ ref: v.ask('blocks')[0].id, from: 0, to: 4 }}); v.run('set-font', {{ value: 'crimson' }}); }})()")
    page.wait_for_function(f"{view}.fontsLoaded().includes('crimson')")
    later = page.evaluate(f"{view}.fontsLoaded()")
    check('only the fonts the document names are fetched at the start, and a family chosen later is fetched then',
          start[0] == ['amiri'] and start[1] == ['fonts', 'program', 'ready', 'room', 'start'] and first == ['Amiri-Regular.ttf'] and later == ['amiri', 'crimson'], (start, first, later))
    # A component can synchronously restyle and repaint within a single animation frame.
    colours = page.evaluate(f"""() => {{
        const v = {view};
        const style = {element}.style;
        const now = performance.now;
        try {{
            performance.now = () => 8000;
            return ['#010203','#040506'].map(ink => {{
                style.setProperty('--ed-selection', ink);
                v.draw();
                return v.cssColor('--ed-selection');
            }});
        }} finally {{
            performance.now = now;
            style.removeProperty('--ed-selection');
        }}
    }}""")
    check('a second draw in one frame sees a new selection colour', colours == ['#010203','#040506'], colours)
    # What is picked and the caret are painted in the page's colours.
    page.evaluate(f"{element}.style.cssText = '--ed-selection: rgb(0 200 0 / 0.5); --ed-caret: rgb(220 0 0)'")
    page.evaluate(f"(() => {{ const v = {view}; v.run('pick-block', {{ ref: v.ask('blocks')[0].id, from: 0, to: 10 }}); v.draw(); }})()")
    page.wait_for_timeout(100)
    painted = page.evaluate(f"""(() => {{ const v = {view}; const c = document.querySelector('.ed-page canvas'); const r = c.width / c.clientWidth, k = v.scale / 64 * r; const b = v.ask('blocks')[0];
        const d = c.getContext('2d').getImageData(b.x * k, b.y * k, 40 * r, 10 * r).data; let green = 0, blue = 0; for (let i = 0; i < d.length; i += 4) {{ green += d[i + 1] > d[i] + 40 && d[i + 1] > d[i + 2] + 40 ? 1 : 0; blue += d[i + 2] > d[i] + 40 ? 1 : 0; }} return [green, blue]; }})()""")
    page.evaluate(f"{element}.style.setProperty('--ed-selection-text', 'rgb(230 0 200)')")
    page.wait_for_timeout(50)
    page.evaluate(f"{view}.draw()")
    tinted = page.evaluate("""() => {
        const canvas = document.querySelector('.ed-page canvas');
        const data = canvas.getContext('2d').getImageData(0, 0, canvas.width, canvas.height).data;
        let count = 0;
        for (let i = 0; i < data.length; i += 4) {
            if (data[i] > 180 && data[i+1] < 70 && data[i+2] > 160) count++;
        }
        return count;
    }""")
    check('an application can choose contrasting ink for selected letters', tinted > 5, tinted)
    page.keyboard.press('End')
    page.wait_for_timeout(100)
    caret = page.evaluate(f"""(() => {{ const v = {view}; const c = v.state.caret; const f = document.querySelector('.ed-page .ed-front') ?? document.querySelectorAll('.ed-page canvas')[1]; const r = f.width / f.clientWidth, k = v.scale / 64 * r;
        const d = f.getContext('2d').getImageData(c.x * k - 2 * r, c.y * k, 4 * r, c.height * k).data; let red = 0; for (let i = 0; i < d.length; i += 4) red += d[i + 3] > 0 && d[i] > 150 && d[i + 1] < 80 ? 1 : 0; return red; }})()""")
    check('what is picked and the caret are painted in the colours the page says', painted[0] > 20 and painted[1] == 0 and caret > 0, (painted, caret))
    # Grips a part of their line long, and the corner's of its own size.
    page.evaluate(f"{element}.style.cssText = '--ed-table-grip-length: 0.8; --ed-table-corner-size: 18px'")
    page.evaluate(f"(() => {{ const v = {view}; v.focus(); v.run('insert-table', {{ rows: 2, cols: 2 }}); }})()")
    page.wait_for_timeout(100)
    grips = page.evaluate(f"""(() => {{ const v = {view}; const cells = v.cellsOn(v.state.caret.page); const cell = cells.find((c) => c.row === 0 && c.col === 0); const b = v.boxOf(cell);
        const one = (n) => document.querySelector('.ed-table-grips .' + n).getBoundingClientRect(); const row = one('ed-grip-row'), col = one('ed-grip-column'), corner = one('ed-grip-table');
        return [row.height / b.height, col.width / b.width, Math.round(corner.width), Math.round(corner.height)]; }})()""")
    check('a table grip runs the part of its row or column the page says, and the corner\'s grip has a size of its own',
          abs(grips[0] - 0.8) < 0.03 and abs(grips[1] - 0.8) < 0.03 and grips[2:] == [18, 18], grips)
    # An entry that opens a panel of the application's beside where it stood.
    told = page.evaluate(f"""(async () => {{ const {{ menus }} = await import('./menus.js'); const editor = {element}; editor.menus.destroy(); window.paneled = null;
        editor.menus = menus(editor.view, {{ context: ['copy', {{ name: 'colours', label: 'Colours', panel: (view, at) => {{ window.paneled = [Boolean(view.run), at.rect.width > 0, at.anchor.isConnected, typeof at.close]; at.close(); window.closed = at.anchor.isConnected; }} }}] }});
        return true; }})()""")
    box = page.evaluate(f"(() => {{ const v = {view}; const c = v.cellsOn(v.state.caret.page)[0]; const b = v.boxOf(c); return [b.left + 8, b.top + 8]; }})()")
    page.mouse.click(box[0], box[1], button='right')
    popup = page.evaluate("document.querySelector('.ed-list [data-entry=colours]').getAttribute('aria-haspopup')")
    page.click('.ed-list [data-entry=colours]')
    paneled = page.evaluate("[window.paneled, window.closed, document.querySelectorAll('.ed-list').length]")
    check('an entry may open a panel of the application\'s, handed where the entry stood and how to close it',
          told and popup == 'dialog' and paneled == [[True, True, True, 'function'], False, 0] and not faults, (popup, paneled, faults))
    page.close()
    # Measured: sixty families given, as an application with a list of fonts gives them; the document names one.
    timed = browser.new_page(viewport={'width': 900, 'height': 700})
    many = []
    timed.on('request', lambda r: many.append(r.url) if '/fixtures/fonts/' in r.url else None)
    timed.goto(url.replace('index.html', 'plain.html'))
    timed.wait_for_function('window.editor !== undefined')
    measured = timed.evaluate("""async () => {
        const { mount } = await import('./mount.js');
        const fonts = Array.from({ length: 60 }, (_, at) => ({ family: `face${at}`, url: `../fixtures/fonts/${at % 2 ? 'CrimsonText' : 'Amiri'}-Regular.ttf?n=${at}` }));
        const host = () => { const one = document.createElement('div'); one.style.cssText = 'width:600px;height:300px;overflow:auto'; document.body.append(one); return one; };
        const all = await mount(host(), { fonts, loadFonts: 'all' });
        const used = await mount(host(), { fonts: fonts.map((font) => ({ ...font, url: font.url + '&again' })) });
        return [Math.round(all.view.started.fonts), all.view.fontsLoaded().length, Math.round(used.view.started.fonts), used.view.fontsLoaded().length];
    }""")
    fetches = [len([u for u in many if '&again' not in u and '?n=' in u]), len([u for u in many if '&again' in u])]
    print(f'web-test: start with sixty families: all fetched {measured[0]} ms, {measured[1]} families, {fetches[0]} files; only those used {measured[2]} ms, {measured[3]} families, {fetches[1]} files')
    check('of sixty families given, starting fetches only the one letters fall back to, where every one was fetched before',
          measured[1] == 60 and measured[3] == 1 and fetches == [60, 1], (measured, fetches))
    timed.close()


def carry_checks(browser, url):
    """A block carried by its grip has a faint copy of itself at the pointer, and near the window's lower edge the pages scroll under it."""
    faults = []
    page = browser.new_page(viewport={'width': 1000, 'height': 600})
    page.on('pageerror', lambda e: faults.append(str(e)))
    page.goto(url.replace('index.html', 'element.html?menus'))
    page.wait_for_function("window.heard.includes('ready')")
    view = "document.querySelector('ed-editor').view"
    page.evaluate(f"""(async () => {{ const v = {view}; v.focus(); for (let n = 0; n < 80; n += 1) {{ v.run('insert-text', {{ text: `Paragraph ${{n}}` }}); if (n < 79) v.run('split-block'); }}
        v.host.scrollTop = 0; await v.whenComplete(); }})()""")
    first = page.evaluate(f"(() => {{ const v = {view}; const b = v.boxOf(v.ask('blocks')[0]); return [b.left + 10, b.top + 6]; }})()")
    page.mouse.move(first[0], first[1])
    page.mouse.move(first[0] + 2, first[1])
    grip = page.evaluate("(() => { const g = document.querySelector('.ed-grip').getBoundingClientRect(); return [g.left + g.width / 2, g.top + g.height / 2]; })()")
    page.mouse.move(grip[0], grip[1])
    page.mouse.down()
    page.mouse.move(grip[0] + 20, grip[1] + 60, steps=4)
    ghost = page.evaluate("(() => { const g = document.querySelector('.ed-carry-ghost'); if (!g) return null; const r = g.getBoundingClientRect(); return [r.top, r.width > 50]; })()")
    page.mouse.move(grip[0] + 20, grip[1] + 120, steps=3)
    ghost2 = page.evaluate("(() => { const g = document.querySelector('.ed-carry-ghost'); return g ? g.getBoundingClientRect().top : null; })()")
    host = page.evaluate(f"(() => {{ const r = {view}.host.getBoundingClientRect(); return [r.bottom, {view}.host.scrollTop]; }})()")
    page.mouse.move(grip[0] + 20, host[0] - 8, steps=3)
    page.wait_for_timeout(600)
    scrolled = page.evaluate(f"{view}.host.scrollTop")
    page.mouse.up()
    after = page.evaluate("[document.querySelectorAll('.ed-carry-ghost').length]")
    page.wait_for_timeout(100)
    still = page.evaluate(f"{view}.host.scrollTop")
    page.wait_for_timeout(200)
    check('a block carried by its grip has a faint copy at the pointer, the pages scroll under it at the window\'s edge, and both stop when it is let go',
          ghost is not None and ghost[1] and ghost2 - ghost[0] > 40 and scrolled > host[1] + 100 and after == [0] and page.evaluate(f"{view}.host.scrollTop") == still and not faults,
          (ghost, ghost2, host, scrolled, after, still, faults))
    page.close()


def host_handle_checks(browser, url):
    """An application that draws the block's handle itself is told where the block is, nothing is drawn by the shell, and its own grip carries the block."""
    faults = []
    page = browser.new_page(viewport={'width': 1000, 'height': 600})
    page.on('pageerror', lambda e: faults.append(str(e)))
    page.goto(url.replace('index.html', 'element.html?menus'))
    page.wait_for_function("window.heard.includes('ready')")
    view = "document.querySelector('ed-editor').view"
    page.evaluate(f"""(async () => {{ const v = {view}; v.focus(); for (let n = 0; n < 4; n += 1) {{ v.run('insert-text', {{ text: `Paragraph ${{n}}` }}); if (n < 3) v.run('split-block'); }}
        v.host.scrollTop = 0; await v.whenComplete(); window.told = [];
        v.onBlockHandle = (info) => window.told.push(info && {{ text: info.block.text, rect: info.rect, page: info.page, line: info.line, rtl: info.rtl }}); }})()""")
    first = page.evaluate(f"(() => {{ const v = {view}; const b = v.boxOf(v.ask('blocks')[0]); return [b.left + 10, b.top + 6]; }})()")
    page.mouse.move(first[0], first[1])
    page.mouse.move(first[0] + 2, first[1])
    told = page.evaluate("window.told.filter(Boolean)")
    drawn = page.evaluate("document.querySelectorAll('.ed-grip, .ed-plus, .ed-block-handle').length")
    rect = told[-1]['rect'] if told else None
    check('an application that draws the handle is told of the block under the mouse, its box inside its page, and the shell draws no grip',
          bool(told) and told[-1]['text'] == 'Paragraph 0' and drawn == 0 and rect['width'] > 0 and told[-1]['line'] > 0
          and told[-1]['page']['left'] <= rect['left'] and told[-1]['rtl'] is False and len(told) == 1 and not faults,
          (told, drawn, faults))
    # A grip of the application's own: let go where pressed it calls `press`; carried below the third block, the block moves there.
    page.evaluate(f"""(() => {{ const v = {view}; const g = document.createElement('div'); g.id = 'own-grip';
        g.style.cssText = 'position:fixed;left:2px;top:2px;width:20px;height:20px;z-index:9'; document.body.append(g);
        window.pressed = 0; g.addEventListener('pointerdown', (e) => v.carryBlock(e, v.ask('blocks')[0], {{ press: () => {{ window.pressed += 1; }} }})); }})()""")
    page.mouse.move(12, 12)
    page.mouse.down()
    page.mouse.up()
    pressed = page.evaluate("window.pressed")
    third = page.evaluate(f"(() => {{ const v = {view}; const b = v.ask('blocks')[2]; const r = v.boxOf({{ ...b, width: 0, height: b.height }}); return [r.left + 20, r.top + r.height - 2]; }})()")
    page.mouse.move(12, 12)
    page.mouse.down()
    page.mouse.move(40, 60, steps=3)
    page.mouse.move(third[0], third[1], steps=6)
    ghost = page.evaluate("""(() => { const c = document.querySelector('.ed-carry-ghost canvas'); if (!c) return 0; const d = c.getContext('2d').getImageData(0, 0, c.width, c.height).data;
        let ink = 0; for (let i = 0; i < d.length; i += 4) if (d[i + 3] && d[i] < 128) ink += 1; return ink; })()""")
    page.mouse.up()
    order = page.evaluate(f"{view}.ask('blocks').map((b) => b.text)")
    check('the block carried is followed by a copy of it as its page shows it, its words dark in it', ghost > 20, ghost)
    check('a press on the application\'s own grip let go where it was calls its press; carried, the block goes where it is let go',
          pressed == 1 and order == ['Paragraph 1', 'Paragraph 2', 'Paragraph 0', 'Paragraph 3'] and not faults,
          (pressed, order, faults))
    page.close()


def host_link_checks(browser, url):
    """An application that draws the link's boxes itself is told of the link at a click and of its words when asked, and new words it answers take the link's place."""
    faults = []
    page = browser.new_page(viewport={'width': 1000, 'height': 600})
    page.on('pageerror', lambda e: faults.append(str(e)))
    page.goto(url.replace('index.html', 'element.html?menus'))
    page.wait_for_function("window.heard.includes('ready')")
    view = "document.querySelector('ed-editor').view"
    page.evaluate(f"""(async () => {{ const v = {view}; v.focus(); v.run('insert-text', {{ text: 'see the terms here' }});
        v.run('pick-block', {{ ref: v.ask('blocks')[0].id, from: 4, to: 13 }}); v.run('set-link', {{ value: 'https://example.com/terms' }});
        v.run('pick-block', {{ ref: v.ask('blocks')[0].id, from: 16, to: 16 }}); v.host.scrollTop = 0; await v.whenComplete();
        window.told = []; v.onLinkBox = (info) => window.told.push(info); }})()""")
    on = page.evaluate(f"(() => {{ const v = {view}; v.run('pick-block', {{ ref: v.ask('blocks')[0].id, from: 7, to: 7 }}); const c = v.state.caret; const b = v.boxOf({{ ...c, width: 0 }}); return [b.left, b.top + b.height / 2]; }})()")
    page.mouse.click(on[0], on[1])
    told = page.evaluate("window.told")
    drawn = page.evaluate("document.querySelectorAll('.ed-linked').length")
    page.mouse.click(on[0] + 300, on[1] + 200)
    gone = page.evaluate("window.told.length ? window.told.at(-1) : 'none'")
    check('an application that draws the link box is told of the link and the caret at a click, of none after, and the shell draws none',
          len(told) == 1 and told[0]['address'] == 'https://example.com/terms' and told[0]['height'] > 0 and drawn == 0 and gone is None and not faults, (told, drawn, gone, faults))
    # The caret's link with its words and place, the caret left where it is; new words take the link's place.
    around = page.evaluate(f"(() => {{ const v = {view}; v.run('pick-block', {{ ref: v.ask('blocks')[0].id, from: 6, to: 6 }}); const a = v.linkAround(); return [a.text, a.from, a.to, v.where().offset, v.picked()]; }})()")
    page.evaluate(f"""() => {{ const v = {view}; window.asked = []; v.askLink = (now, info) => {{ window.asked.push([now, info.text, info.height > 0]); return {{ address: 'example.org', text: 'conditions' }}; }}; }}""")
    page.evaluate(f"{view}.editLink()")
    page.wait_for_timeout(100)
    after = page.evaluate(f"(() => {{ const v = {view}; v.run('pick-block', {{ ref: v.ask('blocks')[0].id, from: 6, to: 6 }}); const a = v.linkAround(); return [v.ask('blocks')[0].text, a?.address, a?.text]; }})()")
    page.evaluate(f"{view}.undo()")
    undone = page.evaluate(f"{view}.ask('blocks')[0].text")
    asked = page.evaluate("window.asked")
    check('the caret\'s link is told with its words, the caret kept; an answer with words writes them in the link\'s place, one step to take back',
          around == ['the terms', 4, 13, 6, None] and asked == [['https://example.com/terms', 'the terms', True]]
          and after == ['see conditions here', 'https://example.org', 'conditions'] and undone == 'see the terms here' and not faults, (around, after, undone, faults))
    page.close()


def host_find_checks(browser, url):
    """An application's own find bar is called at Ctrl+F and Ctrl+H, and the places it finds are picked and replaced through the view."""
    faults = []
    page = browser.new_page(viewport={'width': 1000, 'height': 600})
    page.on('pageerror', lambda e: faults.append(str(e)))
    page.goto(url.replace('index.html', 'element.html?menus'))
    page.wait_for_function("window.heard.includes('ready')")
    view = "document.querySelector('ed-editor').view"
    page.evaluate(f"""(async () => {{ const v = {view}; v.focus(); v.run('insert-text', {{ text: 'one two one two one' }}); await v.whenComplete();
        document.querySelector('ed-editor').finder?.destroy(); window.calls = []; v.onFind = (replacing) => window.calls.push(replacing); }})()""")
    page.keyboard.press('ControlOrMeta+f')
    page.keyboard.press('ControlOrMeta+h')
    calls = page.evaluate("window.calls")
    done = page.evaluate(f"(() => {{ const v = {view}; const found = v.find('one'); v.pickFound(1); v.replaceFound('three', 1); return [found, v.ask('blocks')[0].text, v.foundOnward(), v.find('one')]; }})()")
    check('an application\'s own bar is opened at the keys, and finds, picks and replaces through the view',
          calls == [False, True] and done == [3, 'one two three two one', 1, 2] and not faults, (calls, done, faults))
    page.close()


def table_line_checks(browser, url):
    """A table's lines are taken hold of where they are drawn, their whole length, within six dots: the pointer says so, the column or row follows the mouse at once, and the drag is one step to take back."""
    faults = []
    page = browser.new_page(viewport={'width': 1100, 'height': 800})
    page.on('pageerror', lambda e: faults.append(str(e)))
    page.goto(url.replace('index.html', 'element.html'))
    page.wait_for_function("window.heard.includes('ready')")
    view = "document.querySelector('ed-editor').view"
    page.evaluate(f"{view}.focus()")
    page.keyboard.type('Before')
    page.evaluate(f"{view}.run('insert-table', {{ rows: 2, cols: 2 }})")
    page.keyboard.type('a')
    # The first row is far taller than its words: its lines stand far from its cells' text.
    page.evaluate(f"{view}.run('set-row-height', {{ height: 120 * 64 }})")
    page.wait_for_timeout(100)
    lines = f"""(() => {{ const v = {view}; const g = v.gridsOn(0)[0]; const b = v.boxOf({{ page: 0, x: g.x, y: g.y, width: g.width, height: g.height }}); const k = b.width / g.width;
        return {{ left: b.left, width: b.width, tops: g.tops.map((t) => b.top + (t - g.y) * k), inner: g.edges[0].map((e) => b.left + (e - g.x) * k)[1] }}; }})()"""
    widths = f"{view}.ask('cells').map((c) => Math.round(c.width / 64))"
    cursor = f"getComputedStyle({view}.pages).cursor"
    at = page.evaluate(lines)
    low = at['tops'][0] + (at['tops'][1] - at['tops'][0]) * 0.85
    seen = []
    for dx in (-5, 0, 5):
        page.mouse.move(at['inner'] + dx, low)
        seen.append(page.evaluate(cursor))
    page.mouse.move(at['inner'] + 9, low)
    seen.append(page.evaluate(cursor))
    check('low in a tall row the line between two columns is taken hold of within six dots of it, and no further', seen == ['col-resize'] * 3 + ['text'], seen)
    seen = []
    for dy in (-5, 0, 5):
        page.mouse.move(at['left'] + at['width'] * 0.3, at['tops'][1] + dy)
        seen.append(page.evaluate(cursor))
    check('the line under a tall row is taken hold of where it is drawn, not under the row\'s words', seen == ['row-resize'] * 3, seen)
    # A press low in the tall row, far under its words, puts the caret in that row's cell.
    page.mouse.click(at['inner'] - 60, low)
    page.wait_for_timeout(50)
    caret = page.evaluate(f"{view}.state.caret")
    first = page.evaluate(f"{view}.cellsOn(0).find((c) => c.row === 0 && c.col === 0)")
    check('a press low in a tall cell puts the caret in that cell', caret['y'] == first['y'], (caret, first))
    before = page.evaluate(widths)
    page.mouse.move(at['inner'], low)
    page.mouse.down()
    page.mouse.move(at['inner'] + 30, low, steps=4)
    page.wait_for_timeout(100)
    during = page.evaluate(widths)
    page.mouse.move(at['inner'] + 60, low, steps=4)
    page.mouse.up()
    page.wait_for_timeout(100)
    after = page.evaluate(widths)
    check('a column follows its line while it is dragged, the next one giving what it takes', during != before and after != during and sum(after[:2]) == sum(before[:2]), (before, during, after))
    page.keyboard.press('Control+z')
    page.wait_for_timeout(100)
    check('the drag is one step to take back', page.evaluate(widths) == before, (before, page.evaluate(widths)))
    # Cells picked whole are covered from the line above them, in the colour the page says for them.
    page.evaluate("document.querySelector('ed-editor').style.setProperty('--ed-cells-picked', 'rgb(255 0 0)')")
    at = page.evaluate(lines)
    page.evaluate(f"(() => {{ const v = {view}; const c = v.cellsOn(0).find((c) => c.row === 1 && c.col === 0); v.click(0, c.x + 640, c.y + c.height / 2, false); v.run('pick-row'); }})()")
    page.wait_for_timeout(400)
    red = page.evaluate("""([x, y]) => { return document.elementsFromPoint(x, y).filter((c) => c.tagName === 'CANVAS').map((c) => { const b = c.getBoundingClientRect(); const k = c.width / b.width;
        const d = c.getContext('2d').getImageData(Math.round((x - b.left) * k), Math.round((y - b.top) * k), 1, 1).data; return [d[0], d[1], d[2], d[3]]; }); }""", [at['inner'] - 40, at['tops'][1] + 3])
    check('cells picked whole are covered from the line above them, in the colour the page says', any(ink[0] > 200 and ink[1] < 60 and ink[2] < 60 and ink[3] > 200 for ink in red), red)
    check('no page errors on the lines of a table', not faults, faults)
    page.close()


def table_grip_checks(browser, url):
    """The table under the mouse or the caret has grips for its row, its column, itself and the caret's cell, signs that add a row and a column at its end, and an outline round the cells picked."""
    faults = []
    page = browser.new_page(viewport={'width': 1100, 'height': 800})
    page.on('pageerror', lambda e: faults.append(str(e)))
    page.goto(url.replace('index.html', 'element.html?menus'))
    page.wait_for_function("window.heard.includes('ready')")
    view = "document.querySelector('ed-editor').view"
    page.evaluate(f"{view}.focus()")
    page.keyboard.type('Before')
    page.evaluate(f"{view}.run('insert-table', {{ rows: 3, cols: 3 }})")
    page.keyboard.type('cell')
    settle = "new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done)))"
    grips = f"""(async () => {{ await {settle}; const one = (name) => {{ const e = document.querySelector('.ed-table-grips > .' + name); if (!e) return null; const r = e.getBoundingClientRect(); return [r.left, r.top, r.width, r.height]; }};
        return {{ row: one('ed-grip-row'), column: one('ed-grip-column'), table: one('ed-grip-table'), cell: one('ed-grip-cell'), addRow: one('ed-add-row'), addColumn: one('ed-add-column'), picked: one('ed-cells-picked'),
            rows: new Set({view}.ask('cells').map((c) => c.row)).size, cols: new Set({view}.ask('cells').map((c) => c.col)).size }}; }})()"""
    cell_box = f"(at) => {{ const view = {view}; const cell = view.ask('cells').find((c) => c.row === at[0] && c.col === at[1]); const b = view.boxOf(cell); return [b.left + b.width / 2, b.top + b.height / 2, b.top, b.height]; }}"
    first = page.evaluate(grips)
    check('the table the caret is in has a grip for its row, its column, itself and the caret\'s cell, and signs that add a row and a column',
          all(first[name] for name in ['row', 'column', 'table', 'cell', 'addRow', 'addColumn']) and first['picked'] is None, first)
    # The mouse over the third row: the row's grip stands beside it.
    third = page.evaluate(cell_box, [2, 1])
    page.mouse.move(third[0], third[1])
    page.mouse.move(third[0] + 2, third[1])
    moved = page.evaluate(grips)
    check('the row grip stands beside the row under the mouse', moved['row'] and abs(moved['row'][1] - third[2]) < 6, (moved['row'], third))
    # Its grip picks the row, outlines it and opens what can be done to a row; a colour chosen lies behind its cells only.
    page.mouse.click(moved['row'][0] + 5, moved['row'][1] + 5)
    listed = page.evaluate("[...document.querySelectorAll('.ed-list button')].map((b) => b.dataset.entry)")
    outlined = page.evaluate(grips)
    page.hover('.ed-list [data-entry=cell-fill]')
    page.click('.ed-list [data-entry=cell-fill-green]')
    fills = page.evaluate(f"{view}.ask('cells').map((c) => [c.row, c.col, c.fill ?? null])")
    check('the row grip picks the row, outlines it and lists what is done to a row; a colour chosen lies behind that row\'s cells only',
          'add-row-above' in listed and 'delete-row' in listed and 'delete-column' not in listed and outlined['picked'] is not None
          and all((c[2] == 0xe6f6eaff) == (c[0] == 2) for c in fills), (listed, outlined['picked'], fills))
    # The column grip: what is in the column stands in the middle of its cells.
    page.mouse.move(*page.evaluate(cell_box, [0, 0])[:2])
    page.mouse.move(page.evaluate(cell_box, [0, 0])[0] + 2, page.evaluate(cell_box, [0, 0])[1])
    column = page.evaluate(grips)['column']
    page.mouse.click(column[0] + column[2] / 2, column[1] + 5)
    page.hover('.ed-list [data-entry=cell-align]')
    page.click('.ed-list [data-entry=cell-middle]')
    stands = page.evaluate(f"{view}.ask('cells').map((c) => [c.col, c.stand ?? null])")
    middle_col = [c for c in stands if c[1] == 'middle']
    check('the column grip lists what is done to a column; text put in the middle stands so in that column\'s cells only',
          len(middle_col) == 3 and len({c[0] for c in middle_col}) == 1, stands)
    # The signs at the end add a row and a column there.
    page.mouse.click(*page.evaluate(cell_box, [1, 1])[:2])
    at = page.evaluate(grips)
    page.mouse.click(at['addRow'][0] + at['addRow'][2] / 2, at['addRow'][1] + 6)
    page.mouse.move(*page.evaluate(cell_box, [1, 1])[:2])
    at = page.evaluate(grips)
    page.mouse.click(at['addColumn'][0] + 6, at['addColumn'][1] + at['addColumn'][3] / 2)
    grown = page.evaluate(grips)
    # The table's grip lists what is done to the whole table.
    page.mouse.click(grown['table'][0] + 5, grown['table'][1] + 5)
    whole = page.evaluate("[...document.querySelectorAll('.ed-list button')].map((b) => b.dataset.entry)")
    page.keyboard.press('Escape')
    check('the signs at the end add a row and a column, and the table\'s grip lists what is done to the table',
          [grown['rows'], grown['cols']] == [4, 4] and 'delete-table' in whole and 'title-row' in whole, (grown, whole))
    # The look of the grip beside a block is the page's: what it stands on takes the colours given.
    page.evaluate("document.querySelector('ed-editor').style.cssText = '--ed-block-handle-back: rgb(1, 2, 3); --ed-block-handle-radius: 9px'")
    before = page.evaluate(f"(() => {{ const view = {view}; const block = view.ask('blocks').find((b) => b.text === 'Before'); return view.boxOf(block); }})()")
    page.mouse.move(before['left'] + 10, before['top'] + 8)
    page.mouse.move(before['left'] + 12, before['top'] + 8)
    handle = page.evaluate("(() => { const h = document.querySelector('.ed-block-handle'); const g = document.querySelector('.ed-grip'); if (!h || !g) return null; const s = getComputedStyle(h); const a = h.getBoundingClientRect(), b = g.getBoundingClientRect(); return [s.backgroundColor, s.borderTopLeftRadius, a.left <= b.left && a.right >= b.right]; })()")
    check('what the grip beside a block stands on is drawn as the page says', handle == ['rgb(1, 2, 3)', '9px', True], handle)
    # Left out by a word.
    without = page.evaluate("""(async () => {
        const { menus } = await import('./menus.js');
        const editor = document.querySelector('ed-editor');
        editor.menus.destroy();
        editor.menus = menus(editor.view, { grips: false });
        editor.view.run('add-row');
        return document.querySelector('.ed-table-grips') === null;
    })()""")
    check('`grips: false` leaves the grips out', without and not faults, (without, faults))
    page.close()


def field_name_checks(browser, url):
    """The name in an empty signature's box is no larger than text usually is, and fits the box, whatever text it stands in."""
    faults = []
    page = browser.new_page(viewport={'width': 1100, 'height': 800})
    page.on('console', lambda m: faults.append(m.text) if m.type == 'error' else None)
    page.on('pageerror', lambda e: faults.append(str(e)))
    page.goto(url.replace('index.html', 'element.html'))
    page.wait_for_function("window.heard.includes('ready')")
    element = "document.querySelector('ed-editor')"
    page.evaluate(f"{element}.view.focus()")
    page.keyboard.type('Title')
    # The box of each field as it is told, and the box around the dark ink inside it, in CSS pixels.
    told = f"""(async () => {{
        await new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done)));
        const view = {element}.view;
        const canvas = document.querySelector('.ed-page[data-page="0"] canvas');
        const sheet = canvas.getBoundingClientRect();
        const k = canvas.width / canvas.clientWidth;
        return view.ask('fields').map((field) => {{
            const box = view.boxOf(field);
            const [left, top] = [Math.round((box.left - sheet.left) * k), Math.round((box.top - sheet.top) * k)];
            const [width, height] = [Math.round(box.width * k), Math.round(box.height * k)];
            const data = canvas.getContext('2d').getImageData(left, top, width, height).data;
            let [first, last, from, to] = [height, -1, width, -1];
            for (let y = 0; y < height; y += 1) for (let x = 0; x < width; x += 1) {{
                const at = (y * width + x) * 4;
                if (data[at] < 110 && data[at + 1] < 110 && data[at + 2] < 110) {{
                    first = Math.min(first, y); last = Math.max(last, y); from = Math.min(from, x); to = Math.max(to, x);
                }}
            }}
            return {{ id: field.id, width: field.width, height: field.height, ink: [(to - from + 1) / k, (last - first + 1) / k], box: [box.width, box.height] }};
        }});
    }})()"""
    made = page.evaluate(f"""(() => {{
        const view = {element}.view;
        view.run('set-heading', {{ level: 1 }});
        view.run('insert-field', {{ id: 'sig', name: 'Signature', type: 'signature' }});
        view.run('insert-field', {{ id: 'ini', name: 'Initials of the first party', type: 'initials' }});
        return view.look().size;
    }})()""")
    sig, ini = page.evaluate(told)
    pt = 96 / 72
    check('in a title, the name in an empty signature\'s box is no larger than text usually is, and the box is the size it says',
          made > 12 * 64 and [sig['width'], sig['height']] == [12000, 3840] and 4 < sig['ink'][1] <= 12 * pt and sig['ink'][0] < sig['box'][0] / 2, (made, sig))
    check('a name too long for its box is written smaller, on one line inside the box, which stays as wide as it says',
          [ini['width'], ini['height']] == [6192, 2064] and 3 < ini['ink'][1] <= 10 * pt and ini['ink'][0] <= ini['box'][0] - 6 and not faults, (ini, faults))
    page.close()


def look_checks(browser, url):
    """Looks cleared, looks taken from one text to another, and the document counted, from the bar."""
    faults = []
    view = "document.querySelector('ed-editor').view"
    page = browser.new_page(viewport={'width': 1200, 'height': 700})
    page.on('console', lambda m: faults.append(m.text) if m.type == 'error' else None)
    page.on('pageerror', lambda e: faults.append(str(e)))
    page.goto(url.replace('index.html', 'element.html?toolbar'))
    page.wait_for_function("window.heard.includes('ready')")
    settle = "new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done)))"
    looks = f"(() => {{ const {{ props, mixed }} = {view}.look(); return [props.bold ?? null, props.italic ?? null, props.color ?? null, mixed]; }})()"
    page.evaluate(f"{view}.focus()")
    page.keyboard.type('fancy plain words')
    page.keyboard.press('Home')
    for _ in range(5):
        page.keyboard.press('Shift+ArrowRight')
    page.click('.ed-bar [data-item=bold]')
    page.click('.ed-bar [data-item=italic]')
    page.evaluate(f"{view}.run('set-color', {{ value: 0xff0000ff }})")
    # The brush takes the looks of the picked text; the pointer says so and the button is lit.
    page.click('.ed-bar [data-item=painter]')
    page.evaluate(settle)
    held = page.evaluate(f"[{view}.brush, {view}.pages.style.cursor, document.querySelector('.ed-bar [data-item=painter]').getAttribute('aria-pressed')]")
    # The next text picked with the mouse takes them, once.
    # The last word is picked by a double click just inside the end of the line.
    rtl = page.evaluate(f"{view}.picked()[0].x > {view}.ask('blocks')[0].x + 64 * 100")
    page.keyboard.press('End')
    page.evaluate(settle)
    caret = page.evaluate(f"(() => {{ const c = {view}.state.caret; const spot = {view}.spot(c); const pages = {view}.pages.getBoundingClientRect(); return [pages.left + spot.left, pages.top + spot.top + c.height * {view}.scale / 128]; }})()")
    page.click('.ed-bar [data-item=painter]')
    page.evaluate(settle)
    none = page.evaluate(f"{view}.brush")
    page.keyboard.press('Home')
    page.keyboard.press('Shift+ArrowRight')
    page.click('.ed-bar [data-item=painter]')
    page.mouse.dblclick(caret[0] + (6 if rtl else -6), caret[1])
    page.evaluate(settle)
    given = page.evaluate(f"[{view}.engine.picked_text(), {looks}, {view}.brush, {view}.pages.style.cursor]")
    check('the looks of one text are taken and given to the text picked next, once',
          held[0] == {'bold': True, 'italic': True, 'color': 0xff0000ff} and held[1] == 'copy' and held[2] == 'true' and none is None
          and given == ['words', [True, True, 0xff0000ff, []], None, ''], (held, none, given))
    # Escape gives the brush up; a caret takes the looks at it.
    page.click('.ed-bar [data-item=painter]')
    page.keyboard.press('Escape')
    dropped = page.evaluate(f"[{view}.brush, {view}.ask('blocks')[0].text]")
    check('Escape gives the looks up without touching the text', dropped == [None, 'fancy plain words'], dropped)
    # Cleared: plain again, all of it.
    page.keyboard.press('ControlOrMeta+a')
    page.click('.ed-bar [data-item=clear]')
    plain = page.evaluate(looks)
    check('the looks of picked text are cleared from the bar', plain == [None, None, None, []], plain)
    # A colour is chosen from ready ones under its button; the first of them takes it off again.
    page.keyboard.press('ControlOrMeta+a')
    page.click('.ed-bar [data-item=color]')
    ready = page.evaluate("[document.querySelectorAll('.ed-bar-colors .ed-bar-grid button').length, document.querySelector('.ed-bar-colors [data-color=none]').textContent]")
    page.click(".ed-bar-colors [data-color='#ff0000']")
    red = page.evaluate(f"[{view}.look().props.color ?? null, document.querySelectorAll('.ed-bar-colors').length]")
    page.click('.ed-bar [data-item=highlight]')
    page.click(".ed-bar-colors [data-color='#ffff00']")
    page.click('.ed-bar [data-item=color]')
    if SHOTS:
        page.screenshot(path=f'{SHOTS}/colors.png')
    # Any other colour is the browser's own to ask for: its press is not taken from it.
    more = page.evaluate("(() => { const input = document.querySelector('.ed-bar [data-item=color] input'); let stopped = null; input.addEventListener('click', (event) => { stopped = event.defaultPrevented; event.preventDefault(); }, { once: true }); const seen = (event) => { stopped = stopped ?? event.defaultPrevented; }; document.addEventListener('click', seen, { once: true }); document.querySelector('.ed-bar-colors [data-color=more]').click(); return [stopped, document.querySelectorAll('.ed-bar-colors').length]; })()")
    page.click('.ed-bar [data-item=color]')
    page.click(".ed-bar-colors [data-color=none]")
    auto = page.evaluate(f"[{view}.look().props.color ?? null, {view}.look().props.highlight ?? null]")
    page.click('.ed-bar [data-item=highlight]')
    page.click(".ed-bar-colors [data-color=none]")
    check('a colour is chosen from ready ones under its button, and taken off by the first of them',
          more == [False, 0] and ready == [18, 'اللون التلقائي'] and red == [0xff0000ff, 0] and auto == [None, 0xffff00ff] and page.evaluate(f"{view}.look().props.highlight ?? null") is None, (ready, red, auto))
    # The list of sizes shows the size the text has, said by the text or given by its block.
    page.keyboard.press('End')
    shown_size = page.evaluate(f"(async () => {{ await {settle}; return document.querySelector('.ed-bar [data-item=size]').value; }})()")
    check('the list of sizes shows the size a block gives its text', shown_size == str(12 * 64), shown_size)
    # Counted: the words, the characters, the pages; the picked words too.
    page.keyboard.press('End')
    page.keyboard.press('Enter')
    page.keyboard.type('ثلاث كلمات عربية')
    counted = page.evaluate(f"{view}.count()")
    page.keyboard.press('Shift+Home')
    page.click('.ed-bar [data-item=count]')
    said = page.evaluate("[...document.querySelectorAll('.ed-bar-says div')].map((line) => [line.firstChild.textContent, line.lastChild.textContent])")
    page.mouse.click(600, 500)
    closed = page.evaluate("document.querySelectorAll('.ed-bar-says').length")
    check('the document is counted: its words, its characters, its pages, and the picked words',
          counted == {'words': 6, 'characters': 29, 'spaced': 33, 'pages': 1, 'picked': None}
          and said == [['الكلمات', '6'], ['الأحرف بدون مسافات', '29'], ['الأحرف مع المسافات', '33'], ['الصفحات', '1'], ['كلمات النص المحدد', '3']] and closed == 0, (counted, said, closed))
    # A plain paragraph stands further in and out again; its lines are set apart; it starts a page.
    state = f"(async () => {{ await {settle}; const a = {view}.look().attrs; const q = (n) => document.querySelector(`.ed-bar [data-item=${{n}}]`); return [a['indent-start'] ?? 0, a['line-of-size'] ?? 0, a['page-break-before'] === true, q('outdent').disabled, q('line').value, q('page-break').getAttribute('aria-pressed'), {view}.state.pages]; }})()"
    page.keyboard.press('End')
    start = page.evaluate(state)
    page.click('.ed-bar [data-item=indent]')
    page.click('.ed-bar [data-item=indent]')
    page.select_option('.ed-bar [data-item=line]', '2000')
    page.click('.ed-bar [data-item=page-break]')
    set_ = page.evaluate(state)
    page.click('.ed-bar [data-item=outdent]')
    page.click('.ed-bar [data-item=outdent]')
    page.select_option('.ed-bar [data-item=line]', '')
    page.click('.ed-bar [data-item=page-break]')
    unset = page.evaluate(state)
    check('a paragraph is set further in, its lines apart and on a page of its own from the bar, and back',
          start == [0, 0, False, True, '', 'false', 1] and set_ == [3072, 2000, True, False, '2000', 'true', 2] and unset == [0, 0, False, True, '', 'false', 1], (start, set_, unset))
    # The word key with the erase keys takes a whole word; the command key with Enter starts a page.
    page.keyboard.press('ControlOrMeta+End')
    page.keyboard.press('Control+Backspace')
    word = page.evaluate(f"{view}.ask('blocks').map((block) => block.text)")
    page.keyboard.press('Home')
    page.keyboard.press('Control+Delete')
    on = page.evaluate(f"{view}.ask('blocks').map((block) => block.text)")
    page.keyboard.press('End')
    page.keyboard.press('ControlOrMeta+Enter')
    page.keyboard.type('new page')
    broke = page.evaluate(f"[{view}.state.pages, {view}.ask('blocks').map((block) => [block.text, block.page])]")
    # Each word typed is a step of its own, and so is the page's start.
    page.evaluate(f"{view}.undo()")
    words_back = page.evaluate(f"{view}.ask('blocks').map((block) => block.text)[2]")
    page.evaluate(f"{view}.undo()")
    page.evaluate(f"{view}.undo()")
    one = page.evaluate(f"[{view}.state.pages, {view}.ask('blocks').length, words_back]".replace('words_back', repr(words_back)))
    check('the word key erases a whole word either way, and the command key with Enter starts a page in one step',
          word == ['fancy plain words', 'ثلاث كلمات '] and on == ['fancy plain words', 'كلمات '] and broke == [2, [['fancy plain words', 0], ['كلمات ', 0], ['new page', 1]]] and one == [1, 2, 'new'], (word, on, broke, one))
    # Picked text is taken by the mouse to another place; with the command key a copy of it goes.
    page.evaluate(f"{view}.undo()")
    page.keyboard.press('ControlOrMeta+a')
    page.keyboard.press('Backspace')
    page.keyboard.type('alpha beta gamma')
    page.keyboard.press('Home')
    for _ in range(6):
        page.keyboard.press('Shift+ArrowRight')
    page.click('.ed-bar [data-item=bold]')
    spot = lambda at: page.evaluate(f"(() => {{ const at = {at}; const spot = {view}.spot(at); const pages = {view}.pages.getBoundingClientRect(); return [pages.left + spot.left, pages.top + spot.top + at.height * {view}.scale / 128]; }})()")
    ends = [spot(f"{view}.picked()[0]"), spot(f"{view}.picked()[1]")]
    inside = [(ends[0][0] + ends[1][0]) / 2, ends[0][1]]
    page.keyboard.press('End')
    page.evaluate(settle)
    end = spot(f"{view}.state.caret")
    page.keyboard.press('Home')
    for _ in range(6):
        page.keyboard.press('Shift+ArrowRight')
    page.mouse.move(*inside)
    page.mouse.down()
    page.mouse.move((inside[0] + end[0]) / 2, end[1], steps=3)
    during = page.evaluate(f"[document.querySelectorAll('.ed-drop-caret').length, {view}.pages.style.cursor, {view}.ask('blocks')[0].text]")
    page.mouse.move(end[0], end[1], steps=3)
    page.mouse.up()
    moved = page.evaluate(f"[{view}.ask('blocks').map((block) => block.text), document.querySelectorAll('.ed-drop-caret').length, {view}.pages.style.cursor]")
    page.keyboard.press('Shift+ArrowLeft')
    kept = page.evaluate(f"{view}.look().props.bold ?? null")
    page.evaluate(f"{view}.undo()")
    back = page.evaluate(f"{view}.ask('blocks').map((block) => block.text)")
    # A press on picked text that is let go where it came down only puts the caret there.
    page.keyboard.press('Home')
    for _ in range(6):
        page.keyboard.press('Shift+ArrowRight')
    page.mouse.click(*inside)
    clicked = page.evaluate(f"[{view}.picked(), {view}.ask('blocks')[0].text]")
    check('picked text is drawn to another place with its looks, in one step, and a click on it is a click',
          during == [1, 'move', 'alpha beta gamma'] and moved == [['beta gammaalpha '], 0, ''] and kept is True and back == ['alpha beta gamma'] and clicked == [None, 'alpha beta gamma'], (during, moved, kept, back, clicked))
    # A second click picks the word in Arabic as in English, whichever way the line runs.
    page.keyboard.press('ControlOrMeta+a')
    page.keyboard.press('Backspace')
    page.keyboard.type('هذا نص عربي قصير')
    page.keyboard.press('Home')
    for _ in range(5):
        page.keyboard.press('ArrowLeft')
    page.evaluate(settle)
    at = spot(f"{view}.state.caret")
    page.mouse.dblclick(at[0], at[1])
    arabic = page.evaluate(f"{view}.engine.picked_text()")
    check('a second click picks the word under it in a line that runs from the right', arabic == 'نص', arabic)
    # A step taken back far from the window is gone to and seen; the caret stands where it was made.
    page.keyboard.press('End')
    for _ in range(60):
        page.keyboard.press('Enter')
    page.keyboard.type('far below')
    page.keyboard.press('ControlOrMeta+Home')
    page.keyboard.type('X')
    page.keyboard.press('ControlOrMeta+End')
    page.evaluate(settle)
    low = page.evaluate(f"[{view}.host.scrollTop, {view}.state.caret.page]")
    page.keyboard.press('ControlOrMeta+z')
    page.evaluate(settle)
    seen = page.evaluate(f"[{view}.host.scrollTop, {view}.state.caret.page, {view}.ask('blocks')[0].text]")
    check('a step taken back is gone to, so that it is seen', low[1] >= 1 and seen[1] == 0 and seen[0] < low[0] and seen[2] == 'هذا نص عربي قصير', (low, seen))
    # A press on the room beside the pages leaves the keyboard with the text.
    page.mouse.click(8, 400)
    page.keyboard.type('!')
    beside = page.evaluate(f"[document.activeElement === {view}.input, {view}.ask('blocks')[0].text.includes('!')]")
    check('a press beside the pages leaves the keyboard with the text', beside == [True, True], beside)
    # A link's address is taken as people write it, and with nothing picked it is written out.
    page.keyboard.press('ControlOrMeta+a')
    page.keyboard.press('Backspace')
    page.keyboard.type('see ')
    page.keyboard.press('ControlOrMeta+k')
    page.keyboard.type('www.example.com')
    page.keyboard.press('Enter')
    page.keyboard.type(' now')
    page.keyboard.press('Home')
    for _ in range(6):
        page.keyboard.press('ArrowRight')
    linked = page.evaluate(f"[{view}.ask('blocks')[0].text, {view}.look().props.link ?? null, document.querySelectorAll('.ed-ask').length]")
    page.keyboard.press('End')
    after = page.evaluate(f"{view}.look().props.link ?? null")
    page.keyboard.press('ControlOrMeta+k')
    page.mouse.click(700, 600)
    closed = page.evaluate("document.querySelectorAll('.ed-ask').length")
    # Over text that leads somewhere the pointer is a hand; a click on it offers to go there or change it.
    page.keyboard.press('Home')
    for _ in range(8):
        page.keyboard.press('ArrowRight')
    page.evaluate(settle)
    on = spot(f"{view}.state.caret")
    page.mouse.move(on[0], on[1])
    page.mouse.move(on[0] + 1, on[1])
    hand = page.evaluate(f"[{view}.pages.style.cursor, {view}.pages.title]")
    page.mouse.click(on[0], on[1])
    offered = page.evaluate("[...document.querySelectorAll('.ed-linked a, .ed-linked button')].map((part) => part.dataset.does ?? part.textContent)")
    page.click(".ed-linked button[data-does='remove']")
    unlinked = page.evaluate(f"[{view}.look().props.link ?? null, document.querySelectorAll('.ed-linked').length, {view}.ask('blocks')[0].text]")
    page.evaluate(f"{view}.undo()")
    page.mouse.move(on[0] + 300, on[1] + 200)
    plain = page.evaluate(f"[{view}.pages.style.cursor, {view}.pages.title]")
    check('the pointer over a link is a hand that tells the address, and a click on it offers to follow, change or remove it',
          hand == ['pointer', 'https://www.example.com'] and offered == ['https://www.example.com', 'change', 'remove'] and unlinked == [None, 0, 'see www.example.com now'] and plain == ['', ''], (hand, offered, unlinked, plain))
    check('an address without its start leads where it says, is written out where nothing is picked, and a press elsewhere closes the box',
          linked == ['see www.example.com now', 'https://www.example.com', 0] and after is None and closed == 0, (linked, after, closed))
    # What Word copies: its lists by the sign before each item, its colours by their names.
    page.keyboard.press('ControlOrMeta+a')
    page.keyboard.press('Backspace')
    word_html = '''<html><body>
<p class=MsoListParagraph style='margin-left:36pt;text-indent:-18pt;mso-list:l0 level1 lfo1'><![if !supportLists]><span style='mso-list:Ignore'>1.<span style='font:7.0pt "Times New Roman"'>&nbsp;&nbsp;&nbsp;&nbsp; </span></span><![endif]>First item</p>
<p class=MsoListParagraph style='margin-left:72pt;text-indent:-18pt;mso-list:l0 level2 lfo1'><![if !supportLists]><span style='mso-list:Ignore'>a.<span style='font:7.0pt "Times New Roman"'>&nbsp;&nbsp; </span></span><![endif]>Nested item</p>
<p class=MsoListParagraph style='mso-list:l1 level1 lfo2'><![if !supportLists]><span style='font-family:Symbol;mso-list:Ignore'>·<span style='font:7.0pt "Times New Roman"'>&nbsp;&nbsp; </span></span><![endif]>A dot</p>
<p class=MsoNormal><span style='color:red'>red</span> and <span style='background:yellow;mso-highlight:yellow'>marked</span> and <span style='color:windowtext'>plain</span></p>
</body></html>'''
    page.evaluate(f"{view}.bring({word_html!r})")
    came = page.evaluate(f"[{view}.ask('blocks').map((block) => block.text), {view}.html()]")
    lists = 'data-list="decimal"' in came[1] or '<ol' in came[1]
    check('lists and named colours copied from Word come over as lists and colours',
          came[0][:4] == ['First item', 'Nested item', 'A dot', 'red and marked and plain'] and lists and '<ul' in came[1]
          and 'color:#ff0000' in came[1] and 'background-color:#ffff00' in came[1] and came[1].count('color:#') == 2, came)
    # A second click held and drawn on picks word by word; the word key with the arrows goes by blocks.
    page.keyboard.press('ControlOrMeta+a')
    page.keyboard.press('Backspace')
    page.keyboard.type('alpha beta gamma delta')
    page.keyboard.press('Enter')
    page.keyboard.type('second block')
    page.keyboard.press('Enter')
    page.keyboard.type('third')
    page.evaluate(settle)
    word_at = lambda offset: page.evaluate(f"(() => {{ const view = {view}; view.send(new (view.request().constructor)().press(8, false)); for (let n = 0; n < {offset}; n += 1) view.send(new (view.request().constructor)().press(1, false)); const c = view.state.caret; const spot = view.spot(c); const pages = view.pages.getBoundingClientRect(); return [pages.left + spot.left, pages.top + spot.top + c.height * view.scale / 128]; }})()")
    beta, delta = word_at(8), word_at(19)
    page.mouse.move(beta[0], beta[1])
    page.mouse.down()
    page.mouse.up()
    page.mouse.down()
    page.mouse.move((beta[0] + delta[0]) / 2, delta[1], steps=3)
    page.mouse.move(delta[0], delta[1], steps=3)
    grown = page.evaluate(f"{view}.engine.picked_text()")
    # A hand that trembles a dot between two clicks is still clicking twice.
    page.mouse.up()
    page.keyboard.press('ArrowRight')
    page.wait_for_timeout(600)
    page.mouse.move(beta[0], beta[1])
    page.mouse.down()
    page.mouse.move(beta[0] + 1, beta[1])
    page.mouse.up()
    page.mouse.down()
    trembled = page.evaluate(f"{view}.engine.picked_text()")
    page.mouse.move(delta[0], delta[1], steps=3)
    page.mouse.move(word_at(1)[0], beta[1], steps=3)
    back_words = page.evaluate(f"{view}.engine.picked_text()")
    page.mouse.up()
    page.keyboard.press('ControlOrMeta+End')
    blocks_at = []
    for key in ['Control+ArrowUp', 'Control+ArrowUp', 'Control+ArrowUp', 'Control+ArrowDown', 'Control+ArrowDown', 'Control+ArrowDown']:
        page.keyboard.press(key)
        page.keyboard.type('|')
        blocks_at.append(page.evaluate(f"{view}.ask('blocks').map((block) => block.text).join('/')"))
        page.keyboard.press('Backspace')
    check('a second click held and drawn on picks word by word, either way, and the word key with the arrows goes by blocks',
          grown == 'beta gamma delta' and trembled == 'beta' and back_words == 'alpha beta'
          and blocks_at == ['alpha beta gamma delta/second block/|third', 'alpha beta gamma delta/|second block/third', '|alpha beta gamma delta/second block/third',
                            'alpha beta gamma delta/|second block/third', 'alpha beta gamma delta/second block/|third', 'alpha beta gamma delta/second block/third|'], (grown, back_words, blocks_at))
    # A sign no key types is put in from a box of them; the titles are listed with their pages.
    page.keyboard.press('ControlOrMeta+a')
    page.keyboard.press('Backspace')
    page.evaluate(f"(() => {{ const view = {view}; const kind = view.look().attrs.list; if (kind) view.run('toggle-list', {{ kind }}); view.run('set-heading', {{}}); }})()")
    page.keyboard.type('Intro')
    page.click('.ed-bar [data-item=symbols]')
    page.click(".ed-bar-signs button[data-sign='§']")
    page.keyboard.press('Escape')
    page.mouse.click(600, 600)
    page.keyboard.press('ControlOrMeta+End')
    signed = page.evaluate(f"[{view}.ask('blocks')[0].text, document.querySelectorAll('.ed-bar-signs').length]")
    for at, title in enumerate(['First part', 'Second part']):
        page.keyboard.press('Enter')
        page.keyboard.type(title)
        page.evaluate(f"{view}.run('set-heading', {{ level: {at + 1} }})")
        page.keyboard.press('Enter')
        page.keyboard.type('words under it')
    page.evaluate(f"{view}.run('set-keep', {{ 'page-break-before': true }})")
    page.keyboard.press('ControlOrMeta+Home')
    page.keyboard.press('End')
    page.evaluate(settle)
    page.click('.ed-bar [data-item=contents]')
    listed = page.evaluate(f"{view}.ask('blocks').slice(0, 4).map((block) => [block.text, block.ref ?? null])")
    indent = page.evaluate(f"(() => {{ const view = {view}; view.revealBlock('contents-1'); return view.ask('blocks', {{ ref: 'contents-1' }})[0].x > view.ask('blocks', {{ ref: 'contents-0' }})[0].x || view.ask('blocks', {{ ref: 'contents-1' }})[0].x < view.ask('blocks', {{ ref: 'contents-0' }})[0].x; }})()")
    # Brought up to date: a title renamed and one more are written anew where the list stands.
    page.keyboard.press('ControlOrMeta+End')
    page.keyboard.press('Enter')
    page.keyboard.type('Third part')
    page.evaluate(f"{view}.run('set-heading', {{ level: 1 }})")
    count = page.evaluate(f"{view}.contents()")
    again = page.evaluate(f"{view}.ask('blocks').filter((block) => /^contents-/.test(block.ref ?? '')).map((block) => block.text)")
    page.evaluate(f"{view}.undo()")
    undone = page.evaluate(f"{view}.ask('blocks').filter((block) => /^contents-/.test(block.ref ?? '')).length")
    check('a sign is put in from a box of signs, and the titles are listed with their pages and brought up to date in one step',
          signed == ['Intro§', 0] and listed == [['Intro§', None], ['First part\t1', 'contents-0'], ['Second part\t1', 'contents-1'], ['First part', None]] and indent
          and count == 3 and again == ['First part\t1', 'Second part\t1', 'Third part\t2'] and undone == 2, (signed, listed, indent, count, again, undone))
    # And by itself, a while after the user's own change, as part of that change's step.
    lines = f"{view}.ask('blocks').filter((block) => /^contents-/.test(block.ref ?? '')).map((block) => block.text)"
    page.keyboard.press('ControlOrMeta+End')
    page.keyboard.type(' again')
    page.wait_for_timeout(1500)
    kept = page.evaluate(lines)
    page.evaluate(f"{view}.undo()")
    page.wait_for_timeout(1000)
    back = page.evaluate(lines)
    check('the list of titles is brought up to date by itself after a change, and taken back with it', kept == ['First part\t1', 'Second part\t1', 'Third part again\t2'] and back == ['First part\t1', 'Second part\t1'], (kept, back))
    # Escape, then Tab, leaves the pages; Tab alone is the text's. The field that takes keys says what it is.
    page.evaluate(f"{view}.focus()")
    page.keyboard.press('Tab')
    stays = page.evaluate(f"document.activeElement === {view}.input")
    page.evaluate(f"{view}.undo()")
    page.evaluate("document.body.append(Object.assign(document.createElement('button'), { id: 'after-the-editor', textContent: 'after' }))")
    page.keyboard.press('Escape')
    page.keyboard.press('Tab')
    leaves = page.evaluate(f"[document.activeElement === {view}.input, {view}.input.getAttribute('role'), ({view}.input.getAttribute('aria-label') ?? '').length > 10]")
    page.evaluate("document.getElementById('after-the-editor').remove()")
    check('Tab is the text\'s, and Escape then Tab leaves the pages; the field that takes the keys says what it is', stays is True and leaves == [False, 'textbox', True], (stays, leaves))
    page.evaluate(f"{view}.focus()")
    # The bar is one stop of the Tab key; the arrows walk it and End goes to its last item.
    stops = page.evaluate("[...document.querySelectorAll('.ed-bar [data-item]')].filter((item) => item.tabIndex === 0).length")
    page.focus('.ed-bar [data-item=bold]')
    page.keyboard.press('End')
    last = page.evaluate("[document.activeElement.dataset.item, [...document.querySelectorAll('.ed-bar [data-item]')].filter((item) => item.tabIndex === 0).map((item) => item.dataset.item)]")
    # A list of choices keeps Home and End for itself: from a button they go to the bar's ends.
    page.focus('.ed-bar [data-item=bold]')
    page.keyboard.press('Home')
    first_stop = page.evaluate("document.activeElement.dataset.item")
    check('the bar is one stop of the Tab key, walked by the arrows, Home and End', stops == 1 and last == ['zoom', ['zoom']] and first_stop in ('undo', 'painter', 'redo'), (stops, last, first_stop))
    page.evaluate(f"{view}.focus()")
    # A table is as large as the cell pressed in the grid under its button; the pages as large as chosen.
    page.keyboard.press('ControlOrMeta+End')
    page.keyboard.press('Enter')
    cells_before = page.evaluate(f"{view}.ask('cells').length")
    page.click('.ed-bar [data-item=table]')
    page.hover(".ed-bar-sizes button[data-row='2'][data-col='3']")
    lit = page.evaluate("[document.querySelectorAll('.ed-bar-sizes .ed-lit').length, document.querySelector('.ed-bar-sizes p').textContent]")
    page.click(".ed-bar-sizes button[data-row='2'][data-col='3']")
    made_cells = page.evaluate(f"[{view}.ask('cells').length, document.querySelectorAll('.ed-bar-sizes').length]")
    page.evaluate(f"{view}.undo()")
    page.select_option('.ed-bar [data-item=zoom]', '1.5')
    larger_pages = page.evaluate(f"(async () => {{ await {settle}; return [{view}.zoom, document.querySelector('.ed-bar [data-item=zoom]').value]; }})()")
    page.keyboard.press('ControlOrMeta+0')
    as_is = page.evaluate(f"(async () => {{ await {settle}; return [{view}.zoom, document.querySelector('.ed-bar [data-item=zoom]').value]; }})()")
    check('a table is as large as the cell pressed in the grid, and the pages are shown as large as the list says',
          lit == [6, '\u20662 × 3\u2069'] and made_cells == [cells_before + 6, 0] and larger_pages == [1.5, '1.5'] and as_is == [1, '1'], (lit, made_cells, larger_pages, as_is))
    # Things to tick: a box before each item, ticked and unticked by a press on it, in both directions of text.
    page.keyboard.press('ControlOrMeta+a')
    page.keyboard.press('Backspace')
    page.evaluate(f"(() => {{ const view = {view}; const kind = view.look().attrs.list; if (kind) view.run('toggle-list', {{ kind }}); view.run('set-heading', {{}}); }})()")
    page.keyboard.type('buy paper')
    page.click('.ed-bar [data-item=checks]')
    page.keyboard.press('Enter')
    page.keyboard.type('توقيع العقد')
    page.evaluate(settle)
    boxes = page.evaluate(f"{view}.ask('checks').map((item) => [item.checked, item.page, item.x, item.y, item.height])")
    def press_box(item, side):
        at = page.evaluate(f"(() => {{ const spot = {view}.spot({{ page: {item[1]}, x: {item[2]} + {side} * 12 * 64, y: {item[3]} + {item[4]} / 2 }}); const pages = {view}.pages.getBoundingClientRect(); return [pages.left + spot.left, pages.top + spot.top]; }})()")
        page.mouse.click(at[0], at[1])
        return page.evaluate(f"{view}.ask('checks').map((item) => item.checked)")
    latin = press_box(boxes[0], -1)
    wrong_side = press_box(boxes[0], 1)
    arabic = press_box(boxes[1], 1)
    again = press_box(boxes[1], 1)
    texts_now = page.evaluate(f"{view}.ask('blocks').map((block) => block.text)")
    page.evaluate(f"{view}.setEditable(false)")
    read_only = press_box(boxes[0], -1)
    page.evaluate(f"{view}.setEditable(true)")
    check('a box before a thing to tick is ticked and unticked by a press on it, whichever way its words run',
          [box[0] for box in boxes] == [False, False] and latin == [True, False] and wrong_side == [True, False] and arabic == [True, True] and again == [True, False]
          and texts_now == ['buy paper', 'توقيع العقد'] and read_only == [True, False], (boxes, latin, wrong_side, arabic, again, texts_now, read_only))
    page.evaluate(f"{view}.focus()")
    # A look taken back picks its text again; the wheel with the command key keeps what is under the pointer there.
    page.keyboard.press('ControlOrMeta+a')
    page.keyboard.press('Backspace')
    page.evaluate(f"(() => {{ const view = {view}; const kind = view.look().attrs.list; if (kind) view.run('toggle-list', {{ kind }}); }})()")
    page.keyboard.type('some words to make bold')
    page.keyboard.press('Home')
    for _ in range(4):
        page.keyboard.press('Shift+ArrowRight')
    page.click('.ed-bar [data-item=bold]')
    page.keyboard.press('End')
    page.keyboard.press('ControlOrMeta+z')
    repicked = page.evaluate(f"[{view}.engine.picked_text(), {view}.look().props.bold ?? null]")
    spot_at = page.evaluate(f"(() => {{ const r = {view}.pages.getBoundingClientRect(); return [r.left + r.width * 0.3, r.top + 140]; }})()")
    page.mouse.move(spot_at[0], spot_at[1])
    under = f"(() => {{ const at = {view}.place({{ clientX: {spot_at[0]}, clientY: {spot_at[1]} }}); return [at.page, at.x, at.y]; }})()"
    was_under = page.evaluate(under)
    page.keyboard.down('Control')
    page.mouse.wheel(0, -100)
    page.mouse.wheel(0, -100)
    page.keyboard.up('Control')
    page.evaluate(settle)
    now_under = page.evaluate(f"[{under}, {view}.zoom]")
    page.keyboard.press('ControlOrMeta+0')
    check('a look taken back picks its text again, and the wheel shows the pages larger round the place under the pointer',
          repicked == ['some', None] and now_under[1] > 1.15 and now_under[0][0] == was_under[0] and abs(now_under[0][2] - was_under[2]) < 600, (repicked, was_under, now_under))
    # The words of a note stand at the foot of the page its number is on where the document says so,
    # and are written in there.
    page.keyboard.press('ControlOrMeta+a')
    page.keyboard.press('Backspace')
    page.keyboard.type('words with a note')
    page.evaluate(f"{view}.run('insert-note', {{ text: 'what the note says' }})")
    page.evaluate(settle)
    at_end = page.evaluate(f"(() => {{ const note = {view}.ask('blocks').find((block) => block.text === 'what the note says'); return note.y; }})()")
    page.evaluate(f"{view}.run('set-notes-place', {{ value: 'foot' }})")
    page.evaluate(settle)
    at_foot = page.evaluate(f"(() => {{ const view = {view}; const note = view.ask('blocks').find((block) => block.text === 'what the note says'); const sheet = view.sheetNow(); return [note.page, note.y, note.height, sheet.height - sheet.bottom, note.x]; }})()")
    spot_note = page.evaluate(f"(() => {{ const view = {view}; const note = view.ask('blocks').find((block) => block.text === 'what the note says'); view.host.scrollTop = view.top(0) + note.y * view.scale / 64 - 300; view.draw(); const spot = view.spot({{ page: note.page, x: note.x, y: note.y + note.height / 2 }}); const pages = view.pages.getBoundingClientRect(); return [pages.left + spot.left, pages.top + spot.top]; }})()")
    page.mouse.click(spot_note[0], spot_note[1])
    page.keyboard.press('End')
    page.keyboard.type(' here')
    written = page.evaluate(f"{view}.ask('notes').map((note) => note.text)")
    page.evaluate(f"{view}.run('set-notes-place', {{}})")
    page.evaluate(settle)
    back_end = page.evaluate(f"(() => {{ const note = {view}.ask('blocks').find((block) => block.text === 'what the note says here'); return note.y; }})()")
    check('a note\'s words stand at the foot of the page its number is on where the document says so, and are written in there',
          at_foot[0] == 0 and abs(at_foot[1] + at_foot[2] - at_foot[3]) <= 64 and at_foot[1] > at_end + 64 * 100 and written == ['what the note says here'] and abs(back_end - at_end) <= 64, (at_end, at_foot, written, back_end))
    # A reader counts too, and clears nothing.
    page.evaluate(f"{view}.setEditable(false)")
    page.evaluate(settle)
    read = page.evaluate("['count', 'clear', 'painter'].map((name) => document.querySelector(`.ed-bar [data-item=${name}]`).disabled)")
    check('a reader counts the document and changes no looks', read == [False, True, True], read)
    check('looks and counting raise no fault', not faults, faults)
    page.close()


def menu_checks(browser, url):
    """The ready menus on the pages: over picked text, at a `/`, at a `+`, at the other button."""
    faults = []
    element = "document.querySelector('ed-editor')"
    view = f"{element}.view"
    page = browser.new_page(viewport={'width': 1100, 'height': 700})
    page.on('console', lambda m: faults.append(m.text) if m.type == 'error' else None)
    page.on('pageerror', lambda e: faults.append(str(e)))
    page.goto(url.replace('index.html', 'element.html?menus'))
    page.wait_for_function("window.heard.includes('ready')")
    settle = "new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done)))"
    texts = f"{view}.ask('blocks').map((block) => block.text)"
    entries = "[...document.querySelectorAll('.ed-list button')].map((button) => button.dataset.entry + (button.disabled ? ' (grey)' : '') + (button.getAttribute('aria-selected') === 'true' ? ' *' : ''))"
    page.evaluate(f"{view}.focus()")
    # A `/` where a block starts opens the list; letters narrow it; the arrows walk it; Enter takes one.
    page.keyboard.type('/')
    opened = page.evaluate(entries)
    page.keyboard.type('title')
    narrowed = page.evaluate(entries)
    page.keyboard.press('ArrowDown')
    walked = page.evaluate(entries)
    page.keyboard.press('Enter')
    page.keyboard.type('Heading')
    taken = page.evaluate(f"[{texts}, {view}.look().attrs.level ?? 0, document.querySelectorAll('.ed-list').length]")
    check('a list opens at a sign typed where a block starts, is narrowed by letters, walked by the arrows, and puts in what is chosen',
          opened[0] == 'paragraph *' and 'table' in opened and len(opened) == 12 and narrowed == ['title-1 *', 'title-2', 'title-3'] and walked == ['title-1', 'title-2 *', 'title-3'] and taken == [['Heading'], 2, 0], (opened, narrowed, walked, taken))
    # Escape closes it and the sign stays a sign; inside a line the sign opens nothing.
    page.keyboard.press('Enter')
    page.keyboard.type('/')
    page.keyboard.press('Escape')
    page.keyboard.type('x a/')
    left = page.evaluate(f"[{texts}, document.querySelectorAll('.ed-list').length]")
    check('Escape leaves the sign as it was typed, and a sign inside a line opens nothing', left == [['Heading', '/x a/'], 0], left)
    # At the foot of the window the list stands over its line, all of it seen.
    for _ in range(40):
        page.keyboard.press('Enter')
    page.keyboard.type('/')
    low = page.evaluate("(() => { const box = document.querySelector('.ed-list').getBoundingClientRect(); return [box.top >= 0, box.bottom <= innerHeight, box.height > 100]; })()")
    page.keyboard.press('Escape')
    page.keyboard.press('Backspace')
    for _ in range(40):
        page.keyboard.press('Backspace')
    page.evaluate(f"(async () => {{ {view}.host.scrollTop = 0; scrollTo(0, 0); await {settle}; }})()")
    check('a list opened at the foot of the window stands over its line, inside the window', low == [True, True, True], low)
    # Text picked with the mouse has a small bar over it; its buttons work on what is picked.
    box = page.evaluate(f"(() => {{ const block = {view}.ask('blocks')[0]; const spot = {view}.spot(block); const pages = {view}.pages.getBoundingClientRect(); const k = {view}.scale / 64; return [pages.left + spot.left, pages.top + spot.top + block.height * k / 2, block.width * k]; }})()")
    page.mouse.move(box[0] + 2, box[1])
    page.mouse.down()
    during = None
    page.mouse.move(box[0] + 60, box[1], steps=4)
    during = page.evaluate("document.querySelectorAll('.ed-float').length")
    page.mouse.up()
    page.evaluate(settle)
    floats = page.evaluate("(() => { const bar = document.querySelector('.ed-float'); if (!bar) return null; const box = bar.getBoundingClientRect(); return [[...bar.querySelectorAll('[data-item]')].map((item) => item.dataset.item), box.width > 100]; })()")
    page.click('.ed-float [data-item=italic]')
    page.evaluate(settle)
    slanted = page.evaluate(f"[{view}.look().props.italic ?? null, document.querySelectorAll('.ed-float').length]")
    page.keyboard.press('End')
    page.evaluate(settle)
    gone = page.evaluate("document.querySelectorAll('.ed-float').length")
    check('text picked with the mouse has a small bar over it once the button is let go, and none when nothing is picked',
          during == 0 and floats == [['bold', 'italic', 'underline', 'strike', 'link', 'color', 'highlight'], True] and slanted == [True, 1] and gone == 0, (during, floats, slanted, gone))
    # The other button of the mouse: what can be done there, and only that.
    page.keyboard.press('Enter')
    page.evaluate(f"{view}.run('insert-table', {{ rows: 2, cols: 2 }})")
    page.evaluate(settle)
    cell = page.evaluate(f"(() => {{ const cell = {view}.ask('cells')[0]; const spot = {view}.spot(cell); const pages = {view}.pages.getBoundingClientRect(); return [pages.left + spot.left + 8, pages.top + spot.top + 8]; }})()")
    page.mouse.click(cell[0], cell[1], button='right')
    root = page.evaluate(entries)
    page.hover('.ed-list [data-entry=table-menu]')
    in_table = page.evaluate(entries)
    page.click('.ed-list [data-entry=add-row]')
    rows = page.evaluate(f"[new Set({view}.ask('cells').map((cell) => cell.row)).size, document.querySelectorAll('.ed-list').length]")
    # A row is moved a place and made once more from the same list.
    page.mouse.click(cell[0], cell[1])
    page.keyboard.type('A')
    first_rows = f"{view}.ask('blocks').filter((block) => block.text === 'A').length + ':' + {view}.ask('cells').findIndex((one) => one.row === 0 && one.col === 0)"
    row_of = f"(() => {{ const view = {view}; const caret = view.state.caret; const cell = view.ask('cells').find((one) => one.page === caret.page && caret.y >= one.y && caret.y < one.y + one.height && caret.x >= one.x && caret.x <= one.x + one.width); return cell ? cell.row : null; }})()"
    page.mouse.click(cell[0], cell[1], button='right')
    page.hover('.ed-list [data-entry=table-menu]')
    offered_rows = [name.removesuffix(' *') for name in page.evaluate(entries)]
    page.click('.ed-list [data-entry=row-down]')
    page.evaluate(settle)
    moved_to = page.evaluate(row_of)
    page.evaluate(f"{view}.run('duplicate-row')")
    twice = page.evaluate(f"[{view}.ask('blocks').filter((block) => block.text === 'A').length, new Set({view}.ask('cells').map((cell) => cell.row)).size]")
    for _ in range(3):
        page.evaluate(f"{view}.undo()")
    check('a row is moved a place and made once more from the list at the mouse',
          'row-down' in offered_rows and 'row-up' not in offered_rows and 'duplicate-column' in offered_rows and moved_to == 1 and twice == [2, 4], (offered_rows, moved_to, twice))
    page.mouse.click(box[0] + 20, box[1], button='right')
    in_text = page.evaluate(entries)
    page.mouse.click(box[0] + 300, box[1] + 400)
    shut = page.evaluate("document.querySelectorAll('.ed-list').length")
    check('the other button of the mouse lists what can be done where it was pressed, what is done to a table in a list of its own',
          root == ['paste *', 'paste-plain', 'table-menu'] and [name.removesuffix(' *') for name in in_table[:3]] == ['paste', 'paste-plain', 'table-menu'] and 'add-row' in in_table and 'delete-table' in in_table and 'cell-fill' in in_table
          and 'merge-cells' not in in_table and rows == [3, 0] and in_text == ['paste *', 'paste-plain'] and shut == 0, (root, in_table, rows, in_text, shut))
    # The keys walk into the table's list and into the list of a cell's colours, and back out; a colour chosen lies behind the cell.
    page.mouse.click(cell[0], cell[1], button='right')
    page.mouse.move(2, 2)
    walk = []
    for key in ['ArrowDown', 'ArrowDown', 'ArrowLeft']:
        page.keyboard.press(key)
    walk.append(page.evaluate("[...document.querySelectorAll('.ed-list')].length"))
    picked_entry = "[...document.querySelectorAll('.ed-list')].at(-1)?.querySelector('[aria-selected=true]')?.dataset.entry ?? null"
    walk.append(page.evaluate(picked_entry))
    page.keyboard.press('ArrowRight')
    walk.append(page.evaluate("[...document.querySelectorAll('.ed-list')].length"))
    page.keyboard.press('ArrowLeft')
    for _ in range(12):
        if page.evaluate(picked_entry) == 'cell-fill':
            break
        page.keyboard.press('ArrowDown')
    page.keyboard.press('ArrowLeft')
    page.keyboard.press('ArrowDown')
    walk.append(page.evaluate(picked_entry))
    page.keyboard.press('Enter')
    filled_cell = page.evaluate(f"[{view}.ask('cells').find((one) => one.row === 0 && one.col === 0).fill ?? null, document.querySelectorAll('.ed-list').length]")
    page.evaluate(f"{view}.undo()")
    check('the keys walk into a list of the list and out again, and a colour chosen from it lies behind the cell',
          walk == [2, 'add-row-above', 1, 'cell-fill-blue'] and filled_cell == [0xe7f0ffff, 0], (walk, filled_cell))
    # An application's entries: a picture of its own as SVG text, keys to show, a list of its own, and what it runs.
    told = page.evaluate(f"""(async () => {{
        const {{ menus }} = await import('./menus.js');
        const editor = {element};
        editor.menus.destroy();
        window.ran = [];
        const icon = '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><circle cx="8" cy="8" r="6" fill="currentColor" onload="window.ran.push(1)"/><script>window.ran.push(2)</script></svg>';
        editor.menus = menus(editor.view, {{ context: ['copy', '|', {{ name: 'mine', label: 'Mine', icon, keys: 'Mod+M', run: () => window.ran.push('mine') }},
            {{ name: 'group', label: 'Group', items: [{{ name: 'inner', label: 'Inner', run: () => window.ran.push('inner') }}, {{ name: 'never', label: 'Never', can: () => false, run: () => window.ran.push('never') }}] }}] }});
        return true;
    }})()""")
    page.mouse.click(box[0] + 20, box[1], button='right')
    shown_own = page.evaluate("""(() => { const mine = document.querySelector('.ed-list [data-entry=mine]');
        return [mine.querySelector('.ed-list-icon svg circle') !== null, mine.querySelector('[onload], script') === null, mine.querySelector('kbd').textContent.includes('M'),
            document.querySelector('.ed-list [data-entry=group]').getAttribute('aria-haspopup')]; })()""")
    page.click('.ed-list [data-entry=mine]')
    page.mouse.click(box[0] + 20, box[1], button='right')
    page.hover('.ed-list [data-entry=group]')
    inner = page.evaluate(entries)
    page.click('.ed-list [data-entry=inner]')
    ran = page.evaluate('window.ran')
    page.evaluate(f"""(async () => {{ const {{ menus }} = await import('./menus.js'); const editor = {element}; editor.menus.destroy(); editor.menus = menus(editor.view, {{}}); }})()""")
    check('an application\'s entries show its picture without what would run, its keys and its own lists, and run what it gives',
          told and shown_own == [True, True, True, 'menu'] and 'inner' in inner and 'never' not in inner and ran == ['mine', 'inner'], (shown_own, inner, ran))
    # A sign beside the block under the mouse offers the same list for that block.
    page.mouse.move(box[0] + 30, box[1])
    page.mouse.move(box[0] + 40, box[1])
    plus = page.evaluate("(() => { const plus = document.querySelector('.ed-plus'); if (!plus) return null; const box = plus.getBoundingClientRect(); return [box.left + box.width / 2, box.top + box.height / 2]; })()")
    page.mouse.click(plus[0], plus[1])
    offered = page.evaluate(entries)
    page.click('.ed-list [data-entry=bullets]')
    listed = page.evaluate(f"{view}.look().attrs.list ?? null")
    check('a sign beside the block under the mouse offers the list for that block', len(offered) == 12 and listed == 'bullet' and not faults, (offered, listed, faults))
    # A press on the grip beside a block — not a drag — lists what can be done with that block.
    texts = f"{view}.ask('blocks').map((block) => block.text)"
    def press_grip():
        page.mouse.move(box[0] + 30, box[1])
        page.mouse.move(box[0] + 40, box[1])
        grip = page.evaluate("(() => { const box = document.querySelector('.ed-grip').getBoundingClientRect(); return [box.left + box.width / 2, box.top + box.height / 2]; })()")
        page.mouse.click(grip[0], grip[1])
        return page.evaluate(entries)
    was = page.evaluate(texts)
    about = press_grip()
    about = [name.removesuffix(' *') for name in about]
    way = 'block-up' if 'block-down (grey)' in about else 'block-down'
    page.click(f'.ed-list [data-entry={way}]')
    moved = page.evaluate(texts)
    page.evaluate(f"{view}.undo()")
    press_grip()
    held = page.evaluate(f"{view}.gripped.text")
    page.click('.ed-list [data-entry=block-remove]')
    fewer = page.evaluate(texts)
    page.evaluate(f"{view}.undo()")
    back = page.evaluate(texts)
    check('a press on the grip beside a block lists what can be done with it: moved a place, made something else, taken away',
          len(about) == 11 and 'block-remove' in about and 'title-1' in about and moved != was and sorted(moved) == sorted(was)
          and len(fewer) == len(was) - 1 and sorted(fewer + [held]) == sorted(was) and back == was and not faults, (about, was, moved, held, fewer, back, faults))
    # The other button pressed away from what is picked puts the caret where it was pressed, so
    # that what is chosen is done there; a key pressed while the list is open closes it.
    page.keyboard.press('Control+Home')
    page.keyboard.press('Shift+End')
    page.mouse.click(cell[0], cell[1], button='right')
    elsewhere = page.evaluate(f"[{view}.picked() === null, document.querySelectorAll('.ed-list').length, {view}.ask('cells').some((one) => one.row === 0 && one.col === 0)]")
    page.keyboard.type('k')
    shut_by_key = page.evaluate("document.querySelectorAll('.ed-list').length")
    page.keyboard.press('Backspace')
    check('the other button pressed away from what is picked moves the caret there, and a key closes its list', elsewhere == [True, 1, True] and shut_by_key == 0, (elsewhere, shut_by_key))
    # In a document shown to be read only there is no list and no bar; taken away, the menus leave nothing.
    page.evaluate(f"{view}.setEditable(false)")
    page.mouse.click(box[0] + 20, box[1], button='right')
    read = page.evaluate(entries)
    page.evaluate(f"(() => {{ {element}.menus.destroy(); {view}.setEditable(true); {view}.focus(); }})()")
    page.keyboard.press('Control+End')
    page.keyboard.press('Enter')
    page.keyboard.type('/')
    page.mouse.move(box[0] + 30, box[1])
    page.mouse.move(box[0] + 44, box[1])
    after = page.evaluate("[document.querySelectorAll('.ed-list, .ed-float, .ed-plus').length]")
    check('read only, the mouse is offered nothing to change; taken away, the menus leave nothing behind', read == [] and after == [0] and not faults, (read, after, faults))


# The dark pixels of a page's canvas: how many, and how far right the middle of those in the top
# half of their box stands of the middle of those in its bottom half, in canvas pixels.
DARK = """(page) => {
    const canvas = document.querySelector(`.ed-page[data-page="${page}"] canvas`);
    const { width, height } = canvas;
    const data = canvas.getContext('2d').getImageData(0, 0, width, height).data;
    const dark = [];
    for (let y = 0; y < height; y += 1) for (let x = 0; x < width; x += 1) {
        const at = (y * width + x) * 4;
        if (data[at] < 110 && data[at + 1] < 110 && data[at + 2] < 110) dark.push([x, y]);
    }
    const ys = dark.map(([, y]) => y);
    const [top, bottom] = [Math.min(...ys), Math.max(...ys)];
    const middle = (rows) => rows.reduce((sum, [x]) => sum + x, 0) / Math.max(1, rows.length);
    const upper = dark.filter(([, y]) => y < (top + bottom) / 2);
    const lower = dark.filter(([, y]) => y >= (top + bottom) / 2);
    const xs = dark.map(([x]) => x);
    return { count: dark.length, lean: middle(upper) - middle(lower), height: bottom - top, left: Math.min(...xs), right: Math.max(...xs) };
}"""


def synth_checks(browser, url):
    """A family given as one regular file: its bold is drawn heavier and its italic leaning."""
    faults = []
    view = "document.querySelector('ed-editor').view"
    page = browser.new_page(viewport={'width': 1100, 'height': 700}, device_scale_factor=2)
    page.on('console', lambda m: faults.append(m.text) if m.type == 'error' else None)
    page.on('pageerror', lambda e: faults.append(str(e)))
    page.goto(url.replace('index.html', 'element.html'))
    page.wait_for_function("window.heard.includes('ready')")
    settle = "new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done)))"
    page.evaluate(f"{view}.focus()")
    page.keyboard.type('Hillllll')

    def drawn(*commands):
        page.keyboard.press('Control+a')
        for name, args in commands:
            page.evaluate(f"([name, args]) => {view}.run(name, args)", [name, args])
        page.keyboard.press('ArrowRight')
        page.evaluate(settle)
        return page.evaluate(DARK, 0)

    plain = drawn(('set-size', {'value': 36 * 64}))
    bold = drawn(('toggle-bold', {}))
    check('bold text of a family with one regular file is drawn heavier, where it stood',
          bold['count'] > plain['count'] * 1.2 and abs(bold['left'] - plain['left']) <= 4 and abs(bold['right'] - plain['right']) <= 4,
          (plain, bold))
    italic = drawn(('toggle-bold', {}), ('toggle-italic', {}))
    lean = 0.2 * italic['height'] / 2
    check('italic text of such a family leans: its top stands right of its foot',
          lean * 0.6 < italic['lean'] - plain['lean'] < lean * 1.5 and abs(italic['count'] - plain['count']) < plain['count'] * 0.15,
          (plain, italic, lean))
    both = drawn(('toggle-bold', {}))
    check('bold italic is both', both['count'] > italic['count'] * 1.2 and both['lean'] - plain['lean'] > lean * 0.6, (italic, both))
    # A title is bold by itself: at the size of the body's text it has more ink than the same words there.
    body = drawn(('toggle-bold', {}), ('toggle-italic', {}), ('set-size', {'value': None}))
    title = drawn(('set-heading', {'level': 2}), ('set-text-size', {'value': 12 * 64}))
    check('a title is heavier than the same words in the body, with regular files alone',
          title['count'] > body['count'] * 1.2 and not faults, (body, title, faults))
    page.close()


def list_checks(browser, url):
    """The bar's lists: fonts, kinds of paragraph, sizes, line spacing, and how large the pages are."""
    faults = []
    view = "document.querySelector('ed-editor').view"
    page = browser.new_page(viewport={'width': 1400, 'height': 700})
    page.on('console', lambda m: faults.append(m.text) if m.type == 'error' else None)
    page.on('pageerror', lambda e: faults.append(str(e)))
    page.goto(url.replace('index.html', 'element.html?toolbar'))
    page.wait_for_function("window.heard.includes('ready')")
    settle = "new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done)))"
    # What a list shows now: its value and the words of the entry shown.
    shown = lambda name: page.evaluate(f"(async () => {{ await {settle}; const list = document.querySelector('.ed-bar [data-item={name}]'); return [list.value, list.options[list.selectedIndex]?.textContent ?? null]; }})()")
    offered = lambda name: page.evaluate(f"[...document.querySelectorAll('.ed-bar [data-item={name}] option:not([data-spare])')].map((option) => option.value)")
    page.evaluate(f"{view}.focus()")
    page.keyboard.type('Some words')
    # Fonts: the families the page gave, the caret's family shown — the first, where the text names none.
    families = [offered('font'), page.evaluate(f"{view}.families"), shown('font')]
    page.keyboard.press('Control+a')
    page.select_option('.ed-bar [data-item=font]', 'crimson')
    chosen = [page.evaluate(f"{view}.look().props.font"), shown('font')]
    page.evaluate(f"{view}.run('set-font', {{ value: 'Crimson' }})")
    same = shown('font')
    page.evaluate(f"{view}.run('set-font', {{ value: 'Tahoma' }})")
    unknown = shown('font')
    check('the bar lists the families the page gave and shows the family of the caret\'s text',
          families == [['amiri', 'crimson'], ['amiri', 'crimson'], ['amiri', 'amiri']] and chosen == ['crimson', ['crimson', 'crimson']]
          and same == ['crimson', 'crimson'] and unknown == ['Tahoma', 'Tahoma'], (families, chosen, same, unknown))
    # Six levels of titles.
    levels = offered('block')
    page.select_option('.ed-bar [data-item=block]', '6')
    sixth = [page.evaluate(f"{view}.look().attrs.level"), shown('block')[0]]
    page.select_option('.ed-bar [data-item=block]', '0')
    check('the list of kinds of paragraph has six levels of titles', levels == ['0', '1', '2', '3', '4', '5', '6'] and sixth == [6, '6'], (levels, sixth))
    # A size and a line spacing the lists have not are shown as they are, not as nothing.
    page.keyboard.press('Control+a')
    page.evaluate(f"{view}.run('set-size', {{ value: 13 * 64 }})")
    page.evaluate(f"{view}.run('set-line-height', {{ 'of-size': 1200 }})")
    odd = [shown('size'), shown('line')]
    check('a size and a line spacing the lists have not are shown as they are', odd == [[str(13 * 64), '13'], ['1200', '1.2']], odd)
    # How large the pages are is shown whatever made them so: the list, the window's width, the wheel.
    first = shown('zoom')
    page.select_option('.ed-bar [data-item=zoom]', 'fit')
    fitted = [shown('zoom'), page.evaluate(f"Math.round({view}.zoom * 100)")]
    page.select_option('.ed-bar [data-item=zoom]', '1')
    box = page.locator('.ed-page[data-page="0"]').bounding_box()
    page.mouse.move(box['x'] + 50, box['y'] + 50)
    page.keyboard.down('Control')
    page.mouse.wheel(0, -100)
    page.keyboard.up('Control')
    wheeled = [shown('zoom'), page.evaluate(f"Math.round({view}.zoom * 100)")]
    check('the list of sizes of the pages shows their percentage after they were fitted to the window or turned by the wheel',
          first == ['1', '100%'] and fitted[0][1] == f'{fitted[1]}%' and fitted[1] not in (50, 75, 100, 125, 150, 200)
          and wheeled[0][1] == f'{wheeled[1]}%' and wheeled[1] == 110, (first, fitted, wheeled))
    # A whole page in the window.
    page.select_option('.ed-bar [data-item=zoom]', 'page')
    whole = page.evaluate(f"(async () => {{ await {settle}; const view = {view}; const sheet = document.querySelector('.ed-page').getBoundingClientRect(); return [sheet.height, view.host.clientHeight, sheet.width, view.host.clientWidth]; }})()")
    paged = shown('zoom')
    check('a whole page is fitted into the window from the list',
          whole[1] - 40 <= whole[0] <= whole[1] and whole[2] <= whole[3] and paged[1].endswith('%') and not faults, (whole, paged, faults))
    page.close()


def small_checks(browser, url):
    """Small things of the hand: picking everything, the grip on small pages, the bar over picked
    text, and the printed pages on a telephone."""
    faults = []
    view = "document.querySelector('ed-editor').view"
    page = browser.new_page(viewport={'width': 1100, 'height': 700})
    page.on('console', lambda m: faults.append(m.text) if m.type == 'error' else None)
    page.on('pageerror', lambda e: faults.append(str(e)))
    page.goto(url.replace('index.html', 'element.html?menus'))
    page.wait_for_function("window.heard.includes('ready')")
    settle = "new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done)))"
    page.evaluate(f"""(async () => {{
        const view = {view};
        view.focus();
        for (let n = 0; n < 90; n += 1) {{
            view.run('insert-text', {{ text: `line ${{n}} of a long text that fills pages` }});
            view.run('split-block');
        }}
        view.host.scrollTop = 0;
        await {settle};
    }})()""")
    # Everything picked: the window stays where it was, though the caret is now at the end.
    page.keyboard.press('Control+a')
    all_ = page.evaluate(f"(async () => {{ await {settle}; const view = {view}; return [view.host.scrollTop, scrollY, view.engine.picked_text().length > 2000, view.state.pages > 1]; }})()")
    check('picking everything leaves the window where it was', all_ == [0, 0, True, True], all_)
    page.keyboard.press('ArrowLeft')
    # Text picked with the mouse: the small bar stands under what is picked, covering neither its
    # line nor the one above; with no room below in the window, over it; in the window either way.
    def picked_bar(block):
        spot = page.evaluate(f"""(async (index) => {{
            const view = {view};
            const block = view.ask('blocks')[index];
            const pages = view.pages.getBoundingClientRect();
            const k = view.scale / 64;
            const top = pages.top + view.spot(block).top;
            return [pages.left + view.spot(block).left, top, top + block.height * k];
        }})({block})""")
        page.mouse.move(spot[0] + 2, (spot[1] + spot[2]) / 2)
        page.mouse.down()
        page.mouse.move(spot[0] + 90, (spot[1] + spot[2]) / 2, steps=4)
        page.mouse.up()
        page.evaluate(settle)
        bar = page.evaluate(f"(() => {{ const bar = document.querySelector('.ed-float').getBoundingClientRect(); const host = {view}.host.getBoundingClientRect(); return [bar.top, bar.bottom, bar.left, bar.right, host.top, host.bottom, host.left, host.right]; }})()")
        page.keyboard.press('ArrowLeft')
        return spot, bar
    line, bar = picked_bar(3)
    check('the bar over picked text stands under it, clear of its line and the one above',
          bar[0] >= line[2] and bar[1] <= bar[5] and bar[2] >= bar[6] and bar[3] <= bar[7], (line, bar))
    # The line at the foot of the window.
    page.evaluate(f"(async () => {{ const view = {view}; const block = view.ask('blocks')[20]; const k = view.scale / 64; view.host.scrollTop = view.spot(block).top + block.height * k + 12 - view.host.clientHeight; await {settle}; }})()")
    line, bar = picked_bar(20)
    check('with no room under it in the window the bar stands over the picked text, in the window',
          bar[1] <= line[1] and bar[0] >= bar[4] and line[2] <= bar[5] and line[2] > bar[5] - 40, (line, bar))
    # Pages shown small with a narrow margin: the grip stays on the page, beside the text; with
    # no margin to stand in it is not shown.
    def grip(margin, zoom):
        return page.evaluate(f"""(async ([margin, zoom]) => {{
            const view = {view};
            view.run('set-page', {{ 'margin-start': margin * 64, 'margin-end': margin * 64 }});
            view.setZoom(zoom);
            view.host.scrollTop = 0;
            await view.whenComplete();
            await {settle};
            const block = view.ask('blocks')[2];
            const pages = view.pages.getBoundingClientRect();
            const k = view.scale / 64;
            const at = [pages.left + view.spot(block).left, pages.top + view.spot(block).top + block.height * k / 2];
            return {{ at, text: pages.left + block.x * k, left: pages.left, right: pages.right }};
        }})([{margin}, {zoom}])""")
    def shown_grip(spot):
        page.mouse.move(spot['at'][0] + 30, spot['at'][1])
        page.mouse.move(spot['at'][0] + 32, spot['at'][1])
        return page.evaluate("(() => { const grip = document.querySelector('.ed-grip'); if (!grip) return null; const box = grip.getBoundingClientRect(); return [box.left, box.right]; })()")
    narrow = grip(24, 0.5)
    held = shown_grip(narrow)
    check('on pages shown small the grip beside a block stays on the page, in its margin',
          held is not None and held[0] >= narrow['left'] and held[1] <= narrow['text'] + 0.5, (narrow, held))
    none = grip(8, 0.5)
    hidden = shown_grip(none)
    usual = grip(72, 1)
    stands = shown_grip(usual)
    check('with no margin to stand in the grip is not shown; at the usual size it stands where it did',
          hidden is None and stands is not None and abs(stands[0] - (usual['text'] - 20)) < 1 and not faults, (none, hidden, usual, stands, faults))
    page.close()
    # On a telephone: the pages as they are printed, fitted to the window's width, where the
    # application does not show the document to be read.
    phone = browser.new_context(viewport={'width': 390, 'height': 700}, has_touch=True, is_mobile=True, device_scale_factor=2)
    small = phone.new_page()
    small.on('pageerror', lambda e: faults.append(str(e)))
    small.goto(url.replace('index.html', 'plain.html'))
    small.wait_for_function('window.editor !== undefined')
    small.evaluate("window.editor.run('insert-text', { text: 'A contract as it is printed.' })")
    before = small.evaluate("[window.editor.reading, document.querySelector('.ed-page').getBoundingClientRect().width]")
    small.evaluate(f"(async () => {{ window.editor.fitWidth(); await {settle}; }})()")
    fitted = small.evaluate("(() => { const host = document.getElementById('host'); const sheet = document.querySelector('.ed-page').getBoundingClientRect(); return [window.editor.reading, sheet.width, sheet.left, sheet.right, host.clientWidth, host.scrollWidth, window.editor.sheet.width, window.editor.zoom]; })()")
    check('on a narrow window the printed pages are fitted to its width by one call',
          before[0] is False and before[1] > 700 and fitted[0] is False and fitted[4] - 40 <= fitted[1] <= fitted[4] and fitted[2] >= 0 and fitted[3] <= 390.5
          and fitted[5] <= fitted[4] and abs(fitted[6] - 595) < 1 and fitted[7] < 0.5 and not faults, (before, fitted, faults))
    phone.close()


def find_checks(browser, url):
    """Looking for words and replacing them: the bar at the command key with F and with H."""
    faults = []
    view = "document.querySelector('ed-editor').view"
    page = browser.new_page(viewport={'width': 1100, 'height': 700})
    page.on('console', lambda m: faults.append(m.text) if m.type == 'error' else None)
    page.on('pageerror', lambda e: faults.append(str(e)))
    page.goto(url.replace('index.html', 'element.html'))
    page.wait_for_function("window.heard.includes('ready')")
    texts = f"{view}.ask('blocks').map((block) => block.text)"
    count = "document.querySelector('.ed-find-count').textContent"
    shown = "!document.querySelector('.ed-find').hidden"
    page.evaluate(f"{view}.focus()")
    page.keyboard.type('The Party pays. the party signs.')
    page.keyboard.press('Enter')
    page.keyboard.type('هذا العَقْدُ بين الطرفين، والعقد مُلزِم.')
    page.keyboard.press('Enter')
    page.keyboard.type('Third party, partying.')
    # The key opens the bar; what is typed is looked for at once and the first place is picked.
    before = page.evaluate(shown)
    page.keyboard.press('Control+f')
    page.keyboard.type('party')
    first = page.evaluate(f"[{shown}, {count}, {view}.engine.picked_text(), document.activeElement.type]")
    check('the command key with F opens a bar that looks for what is typed in it and picks the first place',
          before is False and first == [True, '1 من 4', 'Party', 'search'], (before, first))
    # Enter goes on, Shift+Enter back, round the end to the start.
    page.keyboard.press('Enter')
    page.keyboard.press('Enter')
    page.keyboard.press('Enter')
    last = page.evaluate(f"[{count}, {view}.engine.picked_text()]")
    page.keyboard.press('Enter')
    round_ = page.evaluate(count)
    page.keyboard.press('Shift+Enter')
    back = page.evaluate(count)
    check('Enter goes to the next place and Shift+Enter to the one before, round the ends',
          last == ['4 من 4', 'party'] and round_ == '1 من 4' and back == '4 من 4', (last, round_, back))
    # Capitals count where that is asked, and whole words leave out a word the letters are part of.
    page.click(".ed-find button[data-does='case']")
    exact = page.evaluate(count)
    page.click(".ed-find button[data-does='case']")
    page.click(".ed-find button[data-does='whole']")
    whole = page.evaluate(count)
    page.click(".ed-find button[data-does='whole']")
    check('capitals are other letters where that is asked, and whole words leave out longer ones',
          exact.endswith('3') and whole.endswith('3'), (exact, whole))
    # Arabic is found over its short vowels, and the text in the document keeps them.
    page.fill('.ed-find input[type=search]', 'العقد')
    arabic = page.evaluate(f"[{count}, {view}.engine.picked_text()]")
    check('Arabic words are found whether or not they are written with their short vowels',
          arabic == ['1 من 2', 'العَقْدُ'], arabic)
    # Nothing found says so; the text is as it was, with the bar open all the while.
    page.fill('.ed-find input[type=search]', 'nowhere')
    none = page.evaluate(f"[{count}, document.querySelector(\".ed-find button[data-does='next']\").disabled]")
    check('words that stand nowhere are told so', none == ['لا نتائج', True], none)
    # The command key with H shows the line to replace by: one place, then all, each all one step.
    page.keyboard.press('Control+h')
    page.fill('.ed-find input[type=search]', 'party')
    page.fill('.ed-find input[type=text]', 'side')
    page.click(".ed-find button[data-does='one']")
    one = page.evaluate(f"[{texts}[0], {count}]")
    page.click(".ed-find button[data-does='all']")
    all_ = page.evaluate(f"[{texts}, {count}]")
    page.evaluate(f"{view}.undo()")
    undone = page.evaluate(f"{texts}")
    check('one place is replaced, then all of them, and all of them are one step to take back',
          one == ['The side pays. the party signs.', '1 من 3'] and all_[0][0] == 'The side pays. the side signs.' and all_[0][2] == 'Third side, sideing.' and all_[1] == 'لا نتائج'
          and undone[0] == 'The side pays. the party signs.' and undone[2] == 'Third party, partying.', (one, all_, undone))
    # Words put in place that hold what is looked for themselves are passed over: the next place is next.
    page.evaluate(f"window.keptBefore = {view}.engine.snapshot()")
    page.evaluate(f"(() => {{ const view = {view}; view.together(() => {{ view.run('split-block'); view.run('insert-text', {{ text: 'cat dog cat' }}); }}); }})()")
    page.fill('.ed-find input[type=search]', 'cat')
    page.fill('.ed-find input[type=text]', 'cats')
    for _ in range(2):
        page.click(".ed-find button[data-does='one']")
    onward = page.evaluate(f"{texts}.at(-1).slice(0, 13)")
    # A great many places are replaced at once, and soon.
    page.evaluate(f"(() => {{ const view = {view}; view.run('split-block'); view.run('insert-text', {{ text: 'zq '.repeat(600) }}); }})()")
    page.fill('.ed-find input[type=search]', 'zq')
    many = page.evaluate(f"(() => {{ const view = {view}; const from = performance.now(); const done = view.replaceFound('w'); return [done, performance.now() - from < 4000, view.ask('blocks').at(-1).text.slice(0, 8)]; }})()")
    page.evaluate(f"(() => {{ const view = {view}; view.restoreTo(window.keptBefore); view.send(new (view.request().constructor)().press(9, false)); }})()")
    check('words put in place are passed over though they hold what is looked for, and six hundred places are replaced at once',
          onward == 'cats dog cats' and many == [600, True, 'w w w w '], (onward, many))
    # Escape closes the bar, takes the colour away and hands the keyboard back to the pages.
    page.keyboard.press('Escape')
    page.keyboard.type('!')
    closed = page.evaluate(f"[{shown}, {view}.find('party'), {view}.find(''), {texts}.join(' ').includes('!')]")
    check('Escape closes the bar and typing goes on in the pages', closed == [False, 3, 0, True], closed)
    # A place found above the window is brought in below the bar, not under it.
    page.keyboard.press('Control+f')
    page.fill('.ed-find input[type=search]', 'zzzz')
    page.evaluate(f"(() => {{ const host = {view}.host; host.scrollTop = host.scrollHeight; }})()")
    page.fill('.ed-find input[type=search]', 'Third')
    under = page.evaluate(f"(() => {{ const view = {view}; const caret = view.state.caret; const y = view.top(caret.page) + caret.y * view.scale / 64 - view.host.scrollTop;"
                          f" const bar = document.querySelector('.ed-find').getBoundingClientRect(); return [Math.round(y), Math.round(bar.bottom - view.host.getBoundingClientRect().top), {view}.engine.picked_text()]; }})()")
    check('a place found above the window is shown below the bar that looks for it',
          under[2] == 'Third' and under[0] > under[1], under)
    page.keyboard.press('Escape')
    # A page that is only read looks for words and replaces none.
    page.evaluate(f"{view}.setEditable(false)")
    page.evaluate(f"{view}.focus()")
    page.keyboard.press('Control+h')
    read = page.evaluate(f"[{shown}, document.querySelectorAll('.ed-find-row')[1].hidden, {view}.replaceFound('x'), {texts}[2].replace('!', '')]")
    check('a page that is only read looks for words and replaces none', read == [True, True, 0, 'Third party, partying.'], read)
    check('looking for words raises no fault', not faults, faults)
    page.close()
    # The bar's button to look for words: the keys go to the box, as with the command key, and
    # the line to replace by is there; what is typed next is not written over what was picked.
    barred = browser.new_page(viewport={'width': 1300, 'height': 700})
    barred.on('console', lambda m: faults.append(m.text) if m.type == 'error' else None)
    barred.on('pageerror', lambda e: faults.append(str(e)))
    barred.goto(url.replace('index.html', 'element.html?toolbar'))
    barred.wait_for_function("window.heard.includes('ready')")
    barred.evaluate(f"{view}.focus()")
    barred.keyboard.type('one two three')
    barred.keyboard.press('Control+a')
    barred.click('ed-editor [data-item=find]')
    barred.keyboard.type('two')
    pressed = barred.evaluate(f"[{shown}, document.activeElement.type, document.querySelector('.ed-find input[type=search]').value, document.querySelectorAll('.ed-find-row')[1].hidden, {texts}, {view}.engine.picked_text()]")
    check('the button to look for words opens the bar with the keys in its box and the line to replace by',
          pressed == [True, 'search', 'two', False, ['one two three'], 'two'] and not faults, (pressed, faults))
    barred.evaluate(f"{view}.setEditable(false)")
    barred.keyboard.press('Escape')
    barred.click('ed-editor [data-item=find]')
    only_read = barred.evaluate(f"[{shown}, document.activeElement.type, document.querySelectorAll('.ed-find-row')[1].hidden]")
    check('on a page that is only read the button opens the bar without the line to replace by', only_read == [True, 'search', True], only_read)
    barred.close()


def said_checks(browser, url):
    """What the caret comes to is said to a reader of screens, which reads no drawn page."""
    faults = []
    view = "document.querySelector('ed-editor').view"
    page = browser.new_page(viewport={'width': 1100, 'height': 700})
    page.on('console', lambda m: faults.append(m.text) if m.type == 'error' else None)
    page.on('pageerror', lambda e: faults.append(str(e)))
    page.goto(url.replace('index.html', 'element.html'))
    page.wait_for_function("window.heard.includes('ready')")
    said = f"{view}.said.textContent"
    page.evaluate(f"{view}.focus()")
    page.keyboard.type('First line here')
    page.keyboard.press('Enter')
    page.keyboard.press('Enter')
    page.keyboard.type('word ' * 60)
    page.keyboard.type('end')
    live = page.evaluate(f"[{view}.said.getAttribute('aria-live'), {view}.said.getBoundingClientRect().width <= 1, {said}]")
    # A letter passed over is said, then a word, then what is picked.
    page.keyboard.press('ArrowLeft')
    letter = page.evaluate(said)
    page.keyboard.press('Control+ArrowLeft')
    word = page.evaluate(said)
    page.keyboard.press('Shift+Control+ArrowLeft')
    picked = page.evaluate(said)
    # The line gone up to is said whole and no more: the block is many lines long.
    page.keyboard.press('ArrowUp')
    line = page.evaluate(said)
    whole = page.evaluate(f"{view}.ask('blocks').at(-1).text")
    # A block with nothing in it is said to be so, and the block gone into by an arrow is read.
    page.keyboard.press('Control+Home')
    page.keyboard.press('ArrowDown')
    blank = page.evaluate(said)
    page.keyboard.press('ArrowLeft')
    block = page.evaluate(said)
    # What an erasing key takes out is said: the letter before the caret, the word after it.
    page.keyboard.press('End')
    page.keyboard.press('Backspace')
    back = page.evaluate(said)
    page.keyboard.press('Home')
    page.keyboard.press('Control+Delete')
    onward = page.evaluate(said)
    # What was picked over two blocks and erased is said whole; a key that erases nothing says nothing.
    page.keyboard.press('Control+Home')
    page.keyboard.press('Backspace')
    nothing = page.evaluate(said)
    page.keyboard.press('ArrowRight')
    page.keyboard.press('ArrowRight')
    page.keyboard.press('Shift+ArrowLeft')
    page.keyboard.press('Shift+ArrowLeft')
    page.keyboard.press('Backspace')
    over = page.evaluate(said)
    page.evaluate(f"{view}.undo()")
    page.evaluate(f"{view}.undo()")
    page.evaluate(f"{view}.undo()")
    # A block gone into says what it is: a title, an item of a list.
    page.keyboard.press('Control+Home')
    page.evaluate(f"{view}.run('set-heading', {{ level: 2 }})")
    page.keyboard.press('Control+End')
    page.evaluate(f"{view}.run('toggle-list', {{ kind: 'bullet' }})")
    page.keyboard.press('Control+Home')
    page.keyboard.press('End')
    page.keyboard.press('ArrowRight')
    page.keyboard.press('ArrowLeft')
    title = page.evaluate(said)
    page.keyboard.press('End')
    page.keyboard.press('ArrowRight')
    page.keyboard.press('ArrowRight')
    item = page.evaluate(said)
    page.evaluate(f"{view}.say('Clause added')")
    told = page.evaluate(said)
    check('a reader of screens is told the letter, the word, the picked text, the line and the block the caret comes to',
          live == ['assertive', True, ''] and letter == 'd' and word == 'en' and picked == 'word ' and 0 < len(line) < len(whole) and line in whole and line.startswith('word')
          and blank == 'فارغ' and block == 'First line here' and told == 'Clause added' and back == 'e' and onward.strip() == 'First' and nothing == onward and len(over) == 2
          and title == 'عنوان: First line here' and item.startswith('بند: word'),
          (live, letter, word, picked, line[:30], len(line), blank, block, told, back, onward, title, item[:20], nothing, over))
    check('telling a reader of screens raises no fault', not faults, faults)
    # A document of the page alone that is opened again from what it wrote out is written in
    # again, and two such documents name their blocks apart.
    again = page.evaluate(f"""async () => {{
        const first = document.querySelector('ed-editor');
        const open = async (snapshot) => {{
            const next = document.createElement('ed-editor');
            next.setAttribute('fonts', first.getAttribute('fonts'));
            next.style.cssText = 'display:block;height:200px';
            if (snapshot) {{ next.snapshot = snapshot; }}
            const ready = new Promise((done) => next.addEventListener('ready', done));
            document.body.append(next);
            await ready;
            return next;
        }};
        const one = await open(null);
        one.view.focus();
        one.view.insert('written once');
        const two = await open(one.view.snapshot());
        two.view.focus();
        two.view.run('pick-block', {{ ref: two.view.ask('blocks')[0].id, from: 0, to: 0 }});
        two.view.insert('and again ');
        const three = await open(two.view.snapshot());
        three.view.run('pick-block', {{ ref: three.view.ask('blocks')[0].id, from: 0, to: 0 }});
        three.view.insert('thrice ');
        const fresh = await open(null);
        const told = [three.view.text(), one.view.ask('blocks')[0].id !== fresh.view.ask('blocks')[0].id];
        for (const made of [one, two, three, fresh]) {{ made.remove(); }}
        return told;
    }}""")
    check('a document of the page alone is written in again after it is opened from what it wrote out', again == ['thrice and again written once', True], again)
    page.close()


def object_hands(browser, url):
    page = browser.new_page(viewport={'width': 1280, 'height': 920})
    page.goto(url.replace('index.html', 'element.html?menus'))
    page.wait_for_function("window.heard.includes('ready')")
    page.evaluate("""() => {
        const v = window.v = document.querySelector('ed-editor').view;
        v.host.style.setProperty('--ed-selection', '#3367d1');
        v.host.style.setProperty('--ed-selection-text', 'white');
        v.focus();
        v.run('insert-text', {text:'Here is a line that accepts pictures and variables.'});
        v.run('split-block');
        v.run('insert-text', {text:'قبل '});
        const c = document.createElement('canvas');
        v.run('insert-image', {src:c.toDataURL(), alt:'logo', width:50*64, height:40*64});
        v.run('insert-text', {text:' بعد'});
    }""")
    page.wait_for_function("[...v.images.values()].some(i=>i.ready)")
    def position():
        return page.evaluate("() => { const b=v.boxOf(v.ask('images')[0]); return [b.left+b.width/2,b.top+b.height/2] }")
    start = position()
    page.mouse.click(*start)
    blue = page.evaluate("""() => {
        const pic=v.ask('images')[0], c=v.shown.get(0).main, k=c.width/v.pageWidth*v.scale/64;
        return c.getContext('2d').getImageData((pic.x+pic.width/2)*k,(pic.y+pic.height/2)*k,1,1).data[0];
    }""")
    check('a transparent selected picture keeps its paper colour', blue == 255, blue)
    ratio = page.evaluate('v.shown.get(0).main.width/v.pageWidth')
    check('standard density displays get a higher resolution page', ratio >= 1.49, ratio)
    def drag(to):
        page.mouse.move(*position())
        page.mouse.down()
        page.mouse.move(*to, steps=7)
        preview = page.evaluate("document.querySelector('.ed-carried')?.dataset.lands")
        page.mouse.up()
        return preview
    target = [start[0]+80,start[1]+180]
    preview = drag(target)
    image = page.evaluate("v.ask('images')[0]")
    check('an inline picture floats where released with no separate toggle', preview and preview.startswith('float') and image['floats'] and all(abs(a-b)<2 for a,b in zip(position(),target)), (preview,image,position(),target))
    page.mouse.move(*position())
    page.mouse.down()
    page.mouse.move(target[0]+40,target[1]+35,steps=4)
    page.keyboard.press('Escape')
    page.mouse.up()
    check('escape cancels the move and removes the ghost', (page.evaluate("v.ask('images')[0]") == image and not page.locator('.ed-carried').count()))
    to = page.evaluate("() => {const b=v.boxOf(v.ask('blocks')[0]); return [b.left+50,b.top+8]}")
    preview = drag(to)
    moved = page.evaluate("[v.ask('images')[0],v.ask('blocks')[0].text]")
    check('dragging onto words moves the same picture into that line', preview=='line' and not moved[0]['floats'] and moved[0]['alt']=='logo' and '\ufffc' in moved[1], moved)
    page.evaluate('v.undo()')
    check('one undo restores placement',page.evaluate("v.ask('images')[0]")==image)
    page.evaluate("""() => {
        v.pictured=null;
        v.run('insert-table', {rows:2,cols:2});
        v.run('set-cell-fill', {value:0xe2f0daff});
        v.run('insert-text',{text:'Inspection'});
    }""")
    page.keyboard.press('Shift+Home')
    count = page.evaluate("""() => {
        const c=v.shown.get(0).main;
        const data=c.getContext('2d').getImageData(0,0,c.width,c.height).data;
        let n=0;
        for(let i=0;i<data.length;i+=4) if(data[i]===51 && data[i+1]===103 && data[i+2]===209) n++;
        return n;
    }""")
    check('selected text keeps its contrasting background inside a filled cell', count > 150, count)
    page.close()


def last_page_drag(browser, url):
    page = browser.new_page(viewport={'width': 1200, 'height': 800})
    page.goto(url.replace('index.html', 'element.html'))
    page.wait_for_function("window.heard.includes('ready')")
    page.evaluate("window.v=document.querySelector('ed-editor').view; v.focus()")
    page.evaluate("""() => {
        v.run('insert-text', {text:'First'});
        v.run('split-block');
        v.run('set-keep', {'page-break-before':true});
        v.run('insert-text', {text:'Last'});
        v.run('insert-field', {id:'end', name:'End', type:'text', x:180*64,y:510*64});
        v.run('pick-block',{ref:v.ask('blocks')[0].id,from:0,to:0});
        v.host.scrollTop = v.host.scrollHeight;
    }""")
    page.wait_for_timeout(100)
    def last():
        return page.evaluate("""() => {
            const f = v.ask('fields')[0];
            const b = v.boxOf(f);
            return [b.left+b.width/2,b.top+b.height/2,v.host.scrollTop,f.page,v.state.caret.page];
        }""")
    before = last()
    page.mouse.move(*before[:2])
    page.mouse.down()
    page.mouse.move(before[0]+36,before[1]-20,steps=6)
    page.mouse.up()
    moved = last()
    check('moving a field on the last page never follows the caret on the first page',
          before[2] > 500 and before[3:] == [1,0] and moved[2:] == before[2:] and abs(moved[0]-before[0]-36)<1,
          (before,moved))
    page.close()


def picture_checks(browser, url):
    """The bar at a picture that was pressed on: floating, keeping, describing, cutting, taking out."""
    faults = []
    view = "document.querySelector('ed-editor').view"
    page = browser.new_page(viewport={'width': 1100, 'height': 700})
    page.on('console', lambda m: faults.append(m.text) if m.type == 'error' else None)
    page.on('pageerror', lambda e: faults.append(str(e)))
    page.goto(url.replace('index.html', 'element.html?menus'))
    page.wait_for_function("window.heard.includes('ready')")
    images = f"{view}.ask('images', {{ whole: true }})"
    item = lambda name: f".ed-at-picture button[data-item='picture-{name}']"
    state = lambda name: f"(() => {{ const b = document.querySelector(\"{item(name)}\"); return b ? [b.getAttribute('aria-pressed') === 'true', b.disabled] : null; }})()"
    settle = "new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done)))"

    def press(name):
        page.click(item(name))
        page.evaluate(settle)

    page.evaluate(f"{view}.focus()")
    page.keyboard.type('before ')
    # A picture of two colours, forty dots by twenty, written into the document.
    page.evaluate(f"""(() => {{
        const canvas = Object.assign(document.createElement('canvas'), {{ width: 40, height: 20 }});
        const paint = canvas.getContext('2d');
        paint.fillStyle = '#c00'; paint.fillRect(0, 0, 20, 20);
        paint.fillStyle = '#00c'; paint.fillRect(20, 0, 20, 20);
        {view}.run('insert-image', {{ src: canvas.toDataURL('image/png'), width: 120 * 64, height: 60 * 64 }});
    }})()""")
    page.keyboard.type(' after')
    where = lambda: page.evaluate(f"(() => {{ const image = {images}[0]; const spot = {view}.spot(image); const pages = {view}.pages.getBoundingClientRect(); const k = {view}.scale / 64; return [pages.left + spot.left, pages.top + spot.top, image.width * k, image.height * k]; }})()")
    box = where()
    none = page.evaluate("document.querySelectorAll('.ed-at-picture').length")
    page.mouse.click(box[0] + box[2] / 2, box[1] + box[3] / 2)
    shown = page.evaluate("[document.querySelectorAll('.ed-at-picture').length, document.querySelectorAll('.ed-float:not(.ed-at-picture)').length, [...document.querySelectorAll('.ed-at-picture button')].map((b) => b.dataset.item)]")
    check('a picture that is pressed on has a bar of its own, and the bar of picked text stays away',
          none == 0 and shown == [1, 0, ['picture-float', 'picture-wrap', 'picture-lock', 'picture-alt', 'picture-crop', 'picture-start', 'picture-center', 'picture-end', 'picture-remove']], (none, shown))
    # In its line it is put at the line's middle and end, and at its start again; the bar says where it is.
    placed = []
    for side in ['center', 'end', 'start']:
        press(side)
        placed.append([page.evaluate(f"Math.round({images}[0].x / 64)"), page.evaluate(f"{view}.look().attrs.align ?? 'start'"), page.evaluate(state(side))])
    check('a picture in its line is put at the middle, the end and the start of its line from its bar, lit where it is',
          [one[1] for one in placed] == ['center', 'end', 'start'] and all(one[2] == [True, False] for one in placed) and len({one[0] for one in placed}) == 3, placed)
    # A frame stands round it with a handle at each corner; the upper one drawn outward makes it larger.
    frame = page.evaluate("(() => { const f = document.querySelector('.ed-frame'); if (!f) return null; const r = f.getBoundingClientRect(); return [r.left, r.top, r.width, r.height, [...f.querySelectorAll('i')].filter((i) => getComputedStyle(i).display !== 'none').length]; })()")
    page.mouse.move(frame[0], frame[1])
    page.mouse.down()
    page.mouse.move(frame[0] - 40, frame[1] - 20, steps=4)
    page.mouse.up()
    page.evaluate(settle)
    larger = page.evaluate(f"[Math.round({images}[0].width / 64), Math.round({images}[0].height / 64), document.querySelectorAll('.ed-frame').length]")
    page.evaluate(f"{view}.undo()")
    box = where()
    page.mouse.click(box[0] + box[2] / 2, box[1] + box[3] / 2)
    page.mouse.move(box[0] + box[2] / 2, box[1] + box[3] / 2 + 1)
    over = page.evaluate(f"{view}.pages.style.cursor")
    check('a pressed picture has a frame with a handle at each corner, any of which makes it larger or smaller in its shape',
          frame is not None and abs(frame[2] - box[2]) < 2 and frame[4] == 4 and larger[0] > 120 and abs(larger[0] - 2 * larger[1]) <= 1 and larger[2] == 1 and over == 'grab', (frame, box, larger, over))
    # Its frame and handles are a field's: the same line, and the same corner brackets in size, stroke and colour.
    looks = page.evaluate(f"""(() => {{ const v = {view}; const field = document.createElement('div'); field.className = 'ed-field'; field.innerHTML = '<i data-at="nw"></i>'; v.pages.append(field);
        const look = (frame) => {{ const corner = getComputedStyle(frame.querySelector('i[data-at=nw]'), '::before'); const hit = frame.querySelector('i[data-at=nw]').getBoundingClientRect();
            return [getComputedStyle(frame).boxShadow, getComputedStyle(frame).borderRadius, corner.width, corner.borderTopWidth, corner.borderLeftWidth, corner.borderRightWidth, corner.borderTopColor, Math.round(hit.width), getComputedStyle(frame.querySelector('i[data-at=nw]')).cursor]; }};
        const both = [look(document.querySelector('.ed-frame')), look(field)]; field.remove(); return both; }})()""")
    check("a picture's frame and handles look as a field's", looks[0] == looks[1] and looks[0][3:6] == ['2px', '2px', '0px'], looks)
    # Kept as it is: it says so, and is neither floated nor cut until that is taken off.
    press('lock')
    kept = page.evaluate(f"[{images}[0].locked === true, {state('lock')}, {state('float')}, {state('crop')}]")
    press('lock')
    free = page.evaluate(f"[{images}[0].locked === true, {state('lock')}, {state('float')}]")
    check('a picture is kept as it is and let go again from its bar',
          kept == [True, [True, False], [False, True], [False, True]] and free == [False, [False, False], [False, False]], (kept, free))
    # Floating and back in its line; the bar stays with it.
    wrap_off = page.evaluate(state('wrap'))
    press('float')
    floats = page.evaluate(f"[{images}[0].floats, {state('float')}]")
    # Floating, it keeps a handle at each corner; drawn by its upper one, its lower corner stays where it was, one step to take back.
    frame = page.evaluate("(() => { const f = document.querySelector('.ed-frame'); const r = f.getBoundingClientRect(); return [r.left, r.top, [...f.querySelectorAll('i')].filter((i) => getComputedStyle(i).display !== 'none').length]; })()")
    was = page.evaluate(f"{images}[0]")
    page.mouse.move(frame[0], frame[1])
    page.mouse.down()
    page.mouse.move(frame[0] - 30, frame[1] - 15, steps=4)
    page.mouse.up()
    grown = page.evaluate(f"{images}[0]")
    page.evaluate(f"{view}.undo()")
    back = page.evaluate(f"{images}[0]")
    check('a picture that floats is drawn larger by its upper corner, its lower corner staying, one step to take back',
          frame[2] == 4 and grown['width'] > was['width'] + 20 * 64 and abs(grown['x'] + grown['width'] - was['x'] - was['width']) < 64
          and abs(grown['y'] + grown['height'] - was['y'] - was['height']) < 64 and [back[k] for k in 'x y width height'.split()] == [was[k] for k in 'x y width height'.split()],
          (frame, was, grown, back))
    # Floating, the text of its block goes round it where that is asked, and lies under it again.
    press('wrap')
    round_ = page.evaluate(f"[{images}[0].wraps === true, {state('wrap')}]")
    press('wrap')
    under_ = page.evaluate(f"[{images}[0].wraps === true, {state('wrap')}]")
    check('the text goes round a picture that floats, from its bar, and only one that floats',
          wrap_off == [False, True] and round_ == [True, [True, False]] and under_ == [False, [False, False]], (wrap_off, round_, under_))
    press('float')
    inline = page.evaluate(f"[{images}[0].floats, {state('float')}, document.querySelectorAll('.ed-at-picture').length]")
    check('a picture floats over the text and stands in its line again from its bar',
          floats == [True, [True, False]] and inline == [False, [False, False], 1], (floats, inline))
    # What it shows, in words: a small box at the picture, taken with Enter.
    page.click(item('alt'))
    page.keyboard.type('شعار الشركة')
    page.keyboard.press('Enter')
    page.evaluate(settle)
    said = page.evaluate(f"[{images}[0].alt, {state('alt')}, document.querySelectorAll('.ed-ask').length]")
    check('what a picture shows is said in words in a box at the picture', said == ['شعار الشركة', [True, False], 0], said)
    # Cut to its left half: the frame's lower right corner is drawn to the middle of the picture.
    page.click(item('crop'))
    page.wait_for_selector('.ed-crop')
    frame = page.evaluate("(() => { const r = document.querySelector('.ed-crop-frame').getBoundingClientRect(); return [r.left, r.top, r.width, r.height]; })()")
    page.mouse.move(frame[0] + frame[2], frame[1] + frame[3])
    page.mouse.down()
    page.mouse.move(frame[0] + frame[2] / 2, frame[1] + frame[3], steps=4)
    page.mouse.up()
    before = page.evaluate(f"{images}[0]")
    page.click(".ed-crop button[data-does='take']")
    page.wait_for_function(f"{images}[0].src !== {repr(before['src'])}")
    cut = page.evaluate(f"""(async () => {{
        const image = {images}[0];
        const bitmap = await createImageBitmap(await (await fetch(image.src)).blob());
        const canvas = Object.assign(document.createElement('canvas'), {{ width: bitmap.width, height: bitmap.height }});
        canvas.getContext('2d').drawImage(bitmap, 0, 0);
        const dot = (x) => [...canvas.getContext('2d').getImageData(x, 5, 1, 1).data].slice(0, 3);
        return [bitmap.width, bitmap.height, dot(1), dot(bitmap.width - 2), Math.round(image.width / 64), Math.round(image.height / 64), image.alt, document.querySelectorAll('.ed-crop').length];
    }})()""")
    check('a picture is cut to a part of itself, which stands as large as that part did and keeps its words',
          cut == [20, 20, [204, 0, 0], [204, 0, 0], 60, 60, 'شعار الشركة', 0], cut)
    # Escape gives the cutting up and nothing changes; one step back gives the whole picture again.
    page.mouse.click(*[where()[0] + 10, where()[1] + 10])
    page.click(item('crop'))
    page.wait_for_selector('.ed-crop')
    # Enter on the button that gives up gives up: nothing is cut though the frame was drawn in.
    frame = page.evaluate("(() => { const r = document.querySelector('.ed-crop-frame').getBoundingClientRect(); return [r.left, r.top, r.width, r.height]; })()")
    page.mouse.move(frame[0] + frame[2], frame[1] + frame[3])
    page.mouse.down()
    page.mouse.move(frame[0] + frame[2] * 0.7, frame[1] + frame[3], steps=3)
    page.mouse.up()
    cut_src = page.evaluate(f"{images}[0].src")
    page.focus(".ed-crop button[data-does='leave']")
    page.keyboard.press('Enter')
    page.wait_for_function("document.querySelectorAll('.ed-crop').length === 0")
    page.wait_for_timeout(200)
    left_alone = page.evaluate(f"{images}[0].src") == cut_src
    check('Enter on the button that gives the cutting up gives it up', left_alone, left_alone)
    page.evaluate(f"{view}.undo()")
    whole = page.evaluate(f"[{images}[0].src === {repr(before['src'])}, Math.round({images}[0].width / 64), document.querySelectorAll('.ed-crop').length]")
    check('Escape gives the cutting up, and one step back gives the whole picture again', whole == [True, 120, 0], whole)
    # A key is about the text again; the bar goes. Pressed on again, the picture is taken out.
    page.keyboard.press('ArrowLeft')
    gone = page.evaluate("document.querySelectorAll('.ed-at-picture').length")
    box = where()
    page.mouse.click(box[0] + box[2] / 2, box[1] + box[3] / 2)
    page.click(item('remove'))
    out = page.evaluate(f"[{images}.length, document.querySelectorAll('.ed-at-picture').length, {view}.ask('blocks')[0].text]")
    check('a key sends the bar away, and the picture is taken out from its bar', gone == 0 and out == [0, 0, 'before  after'], (gone, out))
    # Read only, a picture has no bar.
    page.evaluate(f"{view}.undo()")
    page.evaluate(f"{view}.setEditable(false)")
    box = where()
    page.mouse.click(box[0] + box[2] / 2, box[1] + box[3] / 2)
    read = page.evaluate(f"[{images}.length, document.querySelectorAll('.ed-at-picture').length]")
    check('read only, a picture has no bar', read == [1, 0], read)
    check('the bar at a picture raises no fault', not faults, faults)
    page.close()


def ruler_checks(browser, url):
    """The ruler over the pages: the sheet's margins and a block's indents, each drawn to change it."""
    faults = []
    view = "document.querySelector('ed-editor').view"
    page = browser.new_page(viewport={'width': 1200, 'height': 700})
    page.on('console', lambda m: faults.append(m.text) if m.type == 'error' else None)
    page.on('pageerror', lambda e: faults.append(str(e)))
    page.goto(url.replace('index.html', 'element.html?ruler'))
    page.wait_for_function("window.heard.includes('ready')")
    settle = "new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done)))"
    page.evaluate(f"{view}.focus()")
    page.keyboard.type('a paragraph to set in from the ruler')
    page.evaluate(settle)
    said = f"(() => {{ const view = {view}; const a = view.look().attrs; const s = view.sheetNow(); return [a['indent-start'] ?? 0, a['first-line'] ?? 0, a['indent-end'] ?? 0, s.start, s.end, s.rtl]; }})()"
    def middle(at):
        return page.evaluate(f"(() => {{ const r = document.querySelector(\".ed-ruler [data-at='{at}']\").getBoundingClientRect(); return [r.left + r.width / 2, r.top + r.height / 2]; }})()")
    def draw(at, by):
        spot = middle(at)
        page.mouse.move(spot[0], spot[1])
        page.mouse.down()
        page.mouse.move(spot[0] + by / 2, spot[1], steps=2)
        page.mouse.move(spot[0] + by, spot[1], steps=2)
        page.mouse.up()
        page.evaluate(settle)
        return page.evaluate(said)
    start = page.evaluate(said)
    # The sheet starts at the right in this page: further in is further left there.
    inward = -1 if start[5] else 1
    k = page.evaluate(f"{view}.scale / 64")
    strip = page.evaluate(f"(() => {{ const s = document.querySelector('.ed-ruler-strip').getBoundingClientRect(); const p = {view}.pages.getBoundingClientRect(); return [Math.abs(s.left - p.left) < 1, Math.abs(s.width - p.width) < 1, document.querySelectorAll('.ed-ruler [data-at]').length]; }})()")
    indented = draw('indent-start', inward * 48)
    first = draw('first-line', inward * 24)
    ended = draw('indent-end', -inward * 36)
    close = lambda value, pixels: abs(value - round(pixels / k / 64) * 64) <= 64
    check('the ruler stands over the page, and its markers set where a block\'s lines start, where its first line does, and where they end',
          strip == [True, True, 5] and start[:3] == [0, 0, 0] and close(indented[0], 48) and indented[1:3] == [0, 0]
          and close(first[1], 24) and first[0] == indented[0] and close(ended[2], 36), (strip, start, indented, first, ended, k))
    # The margins are the document's: an edge drawn inward makes one wider, and one step takes it back.
    wider = draw('margin-start', inward * 30)
    page.evaluate(f"{view}.undo()")
    page.evaluate(settle)
    back = page.evaluate(said)
    check('a margin\'s edge is drawn to make the margin wider, and one step takes that back',
          close(wider[3] - start[3], 30) and wider[4] == start[4] and back[3] == start[3], (start, wider, back))
    # A press on the ruler inside the text's room puts a stop for the tab key there; the stop is
    # drawn along to move it and off the ruler to take it away.
    tabs = f"String({view}.look().attrs.tabs ?? '')"
    box = page.evaluate("(() => { const r = document.querySelector('.ed-ruler-strip').getBoundingClientRect(); return [r.left, r.top, r.width, r.height]; })()")
    page.mouse.click(box[0] + box[2] / 2, box[1] + 6)
    page.evaluate(settle)
    put = page.evaluate(f"[{tabs}, document.querySelectorAll('.ed-ruler-tab').length]")
    stop = page.evaluate("(() => { const r = document.querySelector('.ed-ruler-tab').getBoundingClientRect(); return [r.left + r.width / 2, r.top + r.height / 2]; })()")
    page.mouse.move(stop[0], stop[1])
    page.mouse.down()
    page.mouse.move(stop[0] + 40, stop[1], steps=3)
    page.mouse.up()
    page.evaluate(settle)
    moved_stop = page.evaluate(f"[{tabs}, document.querySelectorAll('.ed-ruler-tab').length]")
    stop = page.evaluate("(() => { const r = document.querySelector('.ed-ruler-tab').getBoundingClientRect(); return [r.left + r.width / 2, r.top + r.height / 2]; })()")
    page.mouse.move(stop[0], stop[1])
    page.mouse.down()
    page.mouse.move(stop[0], stop[1] + 80, steps=3)
    page.mouse.up()
    page.evaluate(settle)
    gone = page.evaluate(f"[{tabs}, document.querySelectorAll('.ed-ruler-tab').length]")
    first_at = int(put[0].split(':')[0]) if put[0] else 0
    moved_at = int(moved_stop[0].split(':')[0]) if moved_stop[0] else 0
    check('a press on the ruler puts a stop for the tab key there, which is drawn along to move it and off the ruler to take it away',
          put[1] == 1 and put[0].endswith(':s') and first_at > 64 and abs(abs(moved_at - first_at) - round(40 / k / 64) * 64) <= 64 and moved_stop[1] == 1 and gone == ['', 0], (put, moved_stop, gone))
    # A reader sees the ruler and draws nothing.
    page.evaluate(f"{view}.setEditable(false)")
    page.evaluate(settle)
    shown = page.evaluate("[...document.querySelectorAll('.ed-ruler [data-at]')].filter((handle) => getComputedStyle(handle).display !== 'none').length")
    check('a reader sees the ruler and has nothing to draw on it', shown == 0, shown)
    check('the ruler raises no fault', not faults, faults)
    page.close()


def spell_checks(browser, url):
    """Spelling checked as it is written: a line under a word no dictionary knows, and what it may have been meant to be."""
    faults = []
    element = "document.querySelector('ed-editor')"
    view = f"{element}.view"
    page = browser.new_page(viewport={'width': 1100, 'height': 700})
    page.on('console', lambda m: faults.append(m.text) if m.type == 'error' else None)
    page.on('pageerror', lambda e: faults.append(str(e)))
    page.goto(url.replace('index.html', 'element.html?menus&spelling'))
    page.wait_for_function("window.heard.includes('ready')")
    page.wait_for_function(f"Boolean({element}.spelling)", timeout=60000)
    spelling = f"{element}.spelling"
    page.evaluate(f"{view}.focus()")
    page.keyboard.type('The agrement of the parties is bindng.')
    page.keyboard.press('Enter')
    page.keyboard.type('يلتزم الطرف الأول بأحكام العقدد وللطرفين فسخه.')
    # The words a dictionary knows — with what Arabic joins to them — are let be; three are not known.
    wrong = page.evaluate(f"[{spelling}.check(), ['agrement', 'parties', 'bindng', 'العقدد', 'وللطرفين', 'فسخه', 'يلتزم'].map((word) => {spelling}.known(word))]")
    check('words no dictionary knows have a line under them, in Arabic and in English, and the others are let be',
          wrong == [3, [False, True, False, False, True, True, True]], wrong)
    lines = page.evaluate(f"(() => {{ const view = {view}; const front = view.shown.get(0).front ?? null; return Boolean(front); }})()")
    # The other button of the mouse on such a word offers what it may have been meant to be; one chosen takes its place.
    def word_spot(block, offset):
        return page.evaluate(f"(() => {{ const view = {view}; view.send(new (view.request().constructor)().press(8, false)); for (let n = 0; n < {block}; n += 1) view.send(new (view.request().constructor)().press(13, false)); for (let n = 0; n < {offset}; n += 1) view.send(new (view.request().constructor)().press(1, false)); const c = view.state.caret; const spot = view.spot(c); const pages = view.pages.getBoundingClientRect(); return [pages.left + spot.left, pages.top + spot.top + c.height * view.scale / 128]; }})()")
    at = word_spot(0, 7)
    page.mouse.click(at[0], at[1], button='right')
    offered = page.evaluate("[...document.querySelectorAll('.ed-list button')].map((button) => button.dataset.entry)")
    page.click(".ed-list button[data-entry='spell:agreement']")
    page.wait_for_timeout(600)
    righted = page.evaluate(f"[{view}.ask('blocks')[0].text, {spelling}.check()]")
    check('the words a slip may have been meant to be are offered at the mouse, and one chosen takes its place',
          offered[0] == 'spell:agreement' and 'spell-ignore' in offered and 'paste' in offered and righted == ['The agreement of the parties is binding.'.replace('binding', 'bindng'), 2], (offered[:6], righted))
    # A word said to be left alone has no line from then on; a word that is known is offered nothing.
    at = word_spot(0, 34)
    page.mouse.click(at[0], at[1], button='right')
    page.click(".ed-list button[data-entry='spell-ignore']")
    left = page.evaluate(f"{spelling}.check()")
    at = word_spot(0, 20)
    page.mouse.click(at[0], at[1], button='right')
    plain = page.evaluate("[...document.querySelectorAll('.ed-list button')].map((button) => button.dataset.entry).filter((entry) => entry.startsWith('spell'))")
    page.keyboard.press('Escape')
    check('a word said to be left alone is left alone, and a word that is known is offered nothing', left == 1 and plain == [], (left, plain))
    # The lines can be taken away and given back; while they are away the mouse offers no other words.
    hidden = page.evaluate(f"(() => {{ const s = {spelling}; s.show(false); return [s.shown, s.check()]; }})()")
    at = word_spot(1, 34)
    page.mouse.click(at[0], at[1], button='right')
    offered_hidden = page.evaluate("[...document.querySelectorAll('.ed-list button')].map((button) => button.dataset.entry).filter((entry) => entry.startsWith('spell'))")
    page.keyboard.press('Escape')
    back = page.evaluate(f"(() => {{ const s = {spelling}; s.show(true); return [s.shown, s.check()]; }})()")
    check('the lines under words not known are taken away and given back, and while away nothing is offered for them',
          hidden == [False, 0] and offered_hidden == [] and back[0] is True and back[1] >= 1, (hidden, offered_hidden, back))
    # Taken away, the lines go.
    page.evaluate(f"{spelling}.destroy()")
    gone = page.evaluate(f"{view}.spelling ?? null")
    check('spelling raises no fault and leaves nothing behind', gone is None and not faults and lines is not None, (gone, faults))
    page.close()


def fold_checks(browser, url):
    """A clause folded down to its title in one view: off its pages, whole in the document."""
    faults = []
    page = browser.new_page(viewport={'width': 1100, 'height': 900})
    page.on('pageerror', lambda e: faults.append(str(e)))
    page.goto(url.replace('index.html', 'plain.html'))
    page.wait_for_function('window.editor !== undefined')
    # A paragraph, a clause that may be left with a body of sixty lines, and a paragraph after it.
    page.evaluate("""async () => {
        const view = window.editor;
        const { Request, MOTION } = window.wire;
        view.run('insert-text', { text: 'Before the clause' });
        view.run('split-block');
        view.run('split-block');
        view.run('insert-text', { text: 'After the clause' });
        view.send(new Request().press(MOTION.up, false));
        view.run('insert-clause', { id: 'fold-c', optional: true });
        view.run('insert-text', { text: 'A clause that may be left' });
        view.send(new Request().press(MOTION.down, false));
        for (let n = 0; n < 60; n += 1) {
            view.run('insert-text', { text: `Line ${n} of the body of the clause.` });
            if (n < 59) view.run('split-block');
        }
        window.folds = 0;
        view.onChange((told) => { window.folds += told.foldsChanged ? 1 : 0; });
        await view.whenComplete();
    }""")
    # Everything that says how the document stands and how it is laid out, page by page.
    stands = """async () => {
        const view = window.editor;
        await view.whenComplete();
        document.getElementById('host').scrollTop = 0;
        await new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done)));
        const after = view.ask('blocks').find((block) => block.text.endsWith('After the clause'));
        // How dark the darkest stroke of the clause's title is drawn: 0 is black.
        const title = view.ask('blocks').find((block) => block.kind === 'clause-title');
        const k = (view.scale * view.pageRatio(0)) / 64;
        const canvas = document.querySelector('.ed-page[data-page="0"] canvas');
        const inked = canvas.getContext('2d').getImageData(0, Math.floor(title.y * k), canvas.width, Math.ceil(title.height * k)).data;
        let darkest = 255;
        for (let at = 0; at < inked.length; at += 4) darkest = Math.min(darkest, inked[at]);
        const { words, characters, spaced } = view.count();
        return {
            pages: view.state.pages,
            digests: Array.from(view.engine.digests(0, view.state.pages)).join(','),
            blocks: JSON.stringify(view.ask('blocks')),
            after: [after.page, after.y],
            html: view.html(), text: view.text(), old: JSON.stringify(view.old()), words: [words, characters, spaced].join(' '),
            folded: view.folded(), told: view.ask('clauses').map((clause) => [clause.id, clause.folded]),
            folds: window.folds, darkest,
        };
    }"""
    whole = page.evaluate(stands)
    ink = page.evaluate(INK, 0)['count']
    done = page.evaluate("[window.editor.fold('no-such-clause'), window.editor.fold('fold-c'), window.editor.fold('fold-c')]")
    folded = page.evaluate(stands)
    less = page.evaluate(INK, 0)['count']
    check('a clause folded shows its title alone: its body is off the pages, and what follows closes up',
          done == [False, True, False] and whole['pages'] > 1 and folded['pages'] == 1 and whole['after'][0] > 0 and folded['after'][0] == 0
          and less < ink / 2 and folded['folds'] == whole['folds'] + 1,
          (done, whole['pages'], folded['pages'], whole['after'], folded['after'], ink, less, folded['folds']))
    check('the view says which clauses it folded, and the title of one is set fainter',
          whole['folded'] == [] and whole['told'] == [['fold-c', False]] and folded['folded'] == ['fold-c'] and folded['told'] == [['fold-c', True]]
          and whole['darkest'] < 60 and folded['darkest'] > 120, (whole['told'], folded['told'], whole['darkest'], folded['darkest']))
    other = [key for key in ('html', 'text', 'old', 'words') if whole[key] != folded[key]]
    check('folding changes nothing in the document: its HTML, its text, the old editor\'s form and the count of words are what they were',
          other == [] and 'Line 59 of the body' in folded['text'], other)
    # The caret passes over what is folded, both ways.
    page.evaluate('window.editor.focus()')
    page.keyboard.press('Control+Home')
    page.keyboard.press('ArrowDown')
    page.keyboard.press('End')
    title = page.evaluate('window.editor.where()')
    page.keyboard.press('ArrowRight')
    over = page.evaluate("(() => { const at = window.editor.where(); return [window.editor.ask('blocks').find((block) => block.id === at.id).text, at.offset]; })()")
    page.keyboard.press('ArrowLeft')
    back = page.evaluate('window.editor.where()')
    check('the caret goes from the folded clause\'s title to the block after it and back',
          over == ['After the clause', 0] and back == title and page.evaluate('window.editor.folded()') == ['fold-c'], (title, over, back))
    # Who only reads may fold and unfold; shown again, every page is what it was to the last stroke.
    reads = page.evaluate("""() => {
        const view = window.editor;
        view.setEditable(false);
        const done = [view.fold('fold-c', false), view.fold('fold-c', true), view.fold('fold-c', false)];
        view.setEditable(true);
        return done;
    }""")
    again = page.evaluate(stands)
    differs = [key for key in ('pages', 'digests', 'blocks', 'html', 'text', 'folded') if whole[key] != again[key]]
    check('unfolded, the document is laid out exactly as before; a reader folds and unfolds too',
          reads == [True, True, True] and differs == [] and again['darkest'] == whole['darkest'], (reads, differs, whole['darkest'], again['darkest']))
    # Erasing backwards at the start of the block after a folded clause would join it to a body
    # nobody sees: the clause is opened, and the join is seen.
    page.evaluate("window.editor.fold('fold-c')")
    page.keyboard.press('Control+Home')
    page.keyboard.press('ArrowDown')
    page.keyboard.press('End')
    page.keyboard.press('ArrowRight')
    before = page.evaluate('window.folds')
    page.keyboard.press('Backspace')
    joined = page.evaluate(stands)
    check('erasing into a folded clause opens it first',
          joined['folded'] == [] and joined['folds'] == before + 1 and 'Line 59 of the body of the clause.After the clause' in joined['text']
          and joined['pages'] > 1, (joined['folded'], joined['folds'], before, joined['pages'], joined['text'][-80:]))
    # Writing in the title leaves it folded; going to words found inside it opens it.
    page.evaluate("window.editor.fold('fold-c')")
    page.keyboard.press('Control+Home')
    page.keyboard.press('ArrowDown')
    page.keyboard.type('X')
    kept = page.evaluate("[window.editor.folded(), window.editor.ask('clauses')[0].title]")
    check('writing in the title of a folded clause leaves it folded', kept[0] == ['fold-c'] and kept[1].startswith('X'), kept)
    found = page.evaluate("""() => {
        const view = window.editor;
        const count = view.find('Line 30 of');
        const before = view.folded();
        const went = view.pickFound(0);
        return [count, before, went, view.folded(), view.engine.picked_text()];
    }""")
    check('going to words found in a folded clause opens it', found == [1, ['fold-c'], True, [], 'Line 30 of'], found)
    # A table among the blocks of a clause is the clause's: folded with it, shown with it, and what
    # the user's own command writes in one of its cells opens the clause.
    page.evaluate("""async () => {
        const view = window.editor;
        const { Request, MOTION } = window.wire;
        view.fold('fold-c', false);
        view.send(new Request().press(MOTION.docEnd, false));
        view.run('split-block');
        view.run('insert-clause', { id: 'fold-t' });
        view.run('insert-text', { text: 'A clause with a table' });
        view.send(new Request().press(MOTION.down, false));
        view.run('insert-text', { text: 'Above the table' });
        view.run('split-block');
        view.run('insert-text', { text: 'Under the table' });
        view.send(new Request().press(MOTION.up, false));
        view.run('insert-table', { rows: 1, cols: 2 });
        view.run('insert-text', { text: 'In a cell' });
        await view.whenComplete();
    }""")
    placed = """async () => {
        const view = window.editor;
        await view.whenComplete();
        const blocks = view.ask('blocks');
        const on = (text) => Number.isInteger(blocks.find((block) => block.text === text)?.page);
        const cell = blocks.find((block) => block.text.endsWith('In a cell'));
        return { order: blocks.map((block) => block.text).slice(-4), cell: cell.id, text: cell.text,
            shown: ['A clause with a table', 'Above the table', cell.text, 'Under the table'].map(on),
            cells: view.ask('cells').filter((one) => Number.isInteger(one.page)).length, folded: view.folded() };
    }"""
    open_ = page.evaluate(placed)
    page.evaluate("window.editor.fold('fold-t')")
    shut = page.evaluate(placed)
    check('the table stands between two blocks of its clause',
          open_['order'] == ['Above the table', 'In a cell', '', 'Under the table'], open_['order'])
    check('folded, the clause\'s table and its cells are on no page',
          open_['shown'] == [True, True, True, True] and open_['cells'] == 2 and shut['shown'] == [True, False, False, False] and shut['cells'] == 0
          and shut['folded'] == ['fold-t'], (open_, shut))
    wrote = page.evaluate("(id) => window.editor.replaceWith('<p>Written in the cell</p>', id)", shut['cell'])
    after = page.evaluate(placed.replace("endsWith('In a cell')", "endsWith('Written in the cell')"))
    check('what the user\'s own command writes in a cell of the folded table opens the clause',
          wrote is not False and after['folded'] == [] and after['cells'] == 2 and after['shown'][2] is True, (wrote, after))
    check('folding reported no errors', not faults, faults)
    # Folded whole, the title goes too: the block after the clause stands where the title stood.
    whole = page.evaluate("""async () => {
        const view = window.editor;
        view.fold('fold-c', false);
        await view.whenComplete();
        const lines = view.ask('clauses').find((c) => c.id === 'fold-c').text.split('\\n').length;
        const at = view.ask('blocks').findIndex((b) => b.text.includes('A clause that may be left'));
        const after = () => view.ask('blocks').slice(at + 1).find((b) => b.page !== undefined && !view.ask('clauses').find((c) => c.id === 'fold-c').text.includes(b.text));
        const title = view.ask('blocks')[at];
        view.fold('fold-c', true);
        await view.whenComplete();
        const titled = after();
        view.fold('fold-c', false);
        await view.whenComplete();
        const was = window.folds;
        const done = view.fold('fold-c', true, { whole: true });
        await view.whenComplete();
        const clause = view.ask('clauses').find((c) => c.id === 'fold-c');
        const moved = after();
        const html = view.html().includes('A clause that may be left');
        view.fold('fold-c', false);
        await view.whenComplete();
        return [done, window.folds - was, clause.folded, clause.foldedWhole && !clause.hidden, moved.page === title.page && Math.abs(moved.y - title.y) < 64 * 24 && moved.y < titled.y, html, view.foldedWhole().length, after().y > title.y];
    }""")
    check('a clause folded whole takes no room in this view, title and all, is told so, and is shown again',
          whole == [True, 2, True, True, True, True, 0, True] and not faults, (whole, faults))
    page.close()


def clause_table_checks(browser, url):
    """Tables in a clause's body are the clause's: read and put back as a wording, copied with it, left with it."""
    faults = []
    page = browser.new_page(viewport={'width': 1100, 'height': 900})
    page.on('pageerror', lambda e: faults.append(str(e)))
    page.goto(url.replace('index.html', 'plain.html'))
    page.wait_for_function('window.editor !== undefined')
    # A clause whose body is a table, a paragraph, a table, a paragraph and a table: one stands
    # first in it, one last.
    made = page.evaluate("""async () => {
        const view = window.editor;
        const { Request, MOTION } = window.wire;
        const table = (text) => { view.run('insert-table', { rows: 1, cols: 2 }); view.run('insert-text', { text }); };
        view.run('insert-text', { text: 'Before' });
        view.run('split-block'); view.run('split-block');
        view.run('insert-text', { text: 'After' });
        view.send(new Request().press(MOTION.up, false));
        view.run('insert-clause', { id: 'w', optional: true });
        view.run('insert-text', { text: 'Title' });
        view.send(new Request().press(MOTION.down, false));
        view.run('insert-text', { text: 'one' });
        view.run('split-block');
        view.run('insert-text', { text: 'two' });
        table('last cell');
        view.send(new Request().press(MOTION.up, false).press(MOTION.up, false));
        table('mid cell');
        view.send(new Request().press(MOTION.up, false).press(MOTION.up, false));
        table('first cell');
        await view.whenComplete();
        window.stands = () => ({ text: view.text(), clauses: view.ask('clauses').map((clause) => clause.text), cells: view.ask('cells').length });
        return window.stands();
    }""")
    body = 'first cell\n\none\nmid cell\n\ntwo\nlast cell\n'
    check('a clause is told with the words of the tables made in it, first, among and last',
          made['clauses'] == [body] and made['cells'] == 6 and made['text'].endswith('\nAfter'), made)
    # Read as a wording and put back, twice: the same clause with the same three tables, none
    # lost and none there twice; and a step back for each.
    put = page.evaluate("""() => {
        const view = window.editor;
        const html = view.clauseHtml('w');
        const done = view.putClauseWording(html, { id: 'w' });
        const once = window.stands();
        const again = view.clauseHtml('w');
        view.putClauseWording(again, { id: 'w' });
        return { tables: (html.match(/<table/g) ?? []).length, starts: html.slice(0, 6), done, once, same: again === html, twice: window.stands() };
    }""")
    check('a wording with tables is read whole and put back as it was: nothing lost, nothing twice',
          put['tables'] == 3 and put['starts'] == '<table' and put['done'] is True and put['once'] == made and put['same'] is True and put['twice'] == made, put)
    # Another wording put in its place takes the old tables away with the old words.
    other = page.evaluate("""() => {
        const view = window.editor;
        view.putClauseWording('<p>Only words now</p>', { id: 'w' });
        const plain = window.stands();
        view.undo();
        return { plain, back: window.stands() };
    }""")
    check('another wording takes the old one\'s tables away with it, and a step back brings them',
          other['plain']['clauses'] == ['Only words now'] and other['plain']['cells'] == 0 and other['plain']['text'].endswith('Only words now\nAfter') and other['back'] == made, other)
    # Copied with its tables and pasted after the document's end, it is a clause with the same body.
    copied = page.evaluate("""() => {
        const view = window.editor;
        const { Request, MOTION } = window.wire;
        const blocks = view.ask('blocks');
        const title = blocks.find((block) => block.text === 'Title');
        const after = blocks.find((block) => block.text === 'After');
        view.send(view.request().run('pick-block', { ref: title.id, from: 0, through: after.id }));
        const html = view.engine.picked_html();
        view.send(new Request().press(MOTION.docEnd, false));
        view.run('split-block');
        view.bring(html);
        return { ...window.stands(), left: null };
    }""")
    check('a clause copied with its tables is pasted as a clause with them',
          copied['clauses'] == [body, body] and copied['cells'] == 12, copied)
    # Left, the first clause is taken out with its tables by the command that takes a clause out.
    gone = page.evaluate("""() => {
        const view = window.editor;
        view.run('remove-clause', { id: 'w' });
        return window.stands();
    }""")
    check('a clause taken out goes with its tables', gone['clauses'] == [body] and gone['cells'] == 6 and gone['text'].startswith('Before\nAfter\n'), gone)
    check('clauses with tables reported no errors', not faults, faults)
    page.close()


def put_checks(browser, url):
    """What an application's user drags onto the pages, the words in an empty paragraph, and the keyboard taken and given up."""
    faults = []
    element = "document.querySelector('ed-editor')"
    view = f"{element}.view"
    page = browser.new_page(viewport={'width': 1100, 'height': 700})
    page.on('console', lambda m: faults.append(m.text) if m.type == 'error' else None)
    page.on('pageerror', lambda e: faults.append(str(e)))
    page.goto(url.replace('index.html', 'element.html?hint=Write%20or%20press%20%2F'))
    page.wait_for_function("window.heard.includes('ready')")
    settle = "new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done)))"
    page.evaluate(f"{view}.focus()")
    page.evaluate(settle)
    hinted = page.evaluate(INK, 0)['count']
    page.keyboard.type('a')
    page.evaluate(settle)
    written = page.evaluate(INK, 0)['count']
    page.keyboard.press('Enter')
    page.evaluate(settle)
    again = page.evaluate(INK, 0)['count']
    page.evaluate(f"(() => {{ {view}.hint = ''; {view}.draw(); }})()")
    without = page.evaluate(INK, 0)['count']
    heard = page.evaluate("window.heard.includes('focused')")
    check('an empty paragraph the caret stands in shows words that say what can be done, and the page tells when it takes the keyboard',
          hinted > 5 * written and again > hinted and without == written and heard, (hinted, written, again, without, heard))
    # A field dragged from a list of the application's: dropped, it stands in the line where it fell;
    # with the shift key it floats there. In a block that reads from the right as well.
    page.keyboard.type('Line two is here')
    page.keyboard.press('Enter')
    page.keyboard.type('\u0633\u0637\u0631 \u0639\u0631\u0628\u064a \u0647\u0646\u0627')
    page.evaluate(settle)
    dropped = page.evaluate(f"""async () => {{
        const {{ DRAGGED }} = await import('./editor.js');
        const view = {view};
        const blocks = view.ask('blocks');
        const pages = view.pages.getBoundingClientRect();
        const k = view.scale / 64;
        const drop = (block, across, down, asked, shiftKey) => {{
            const carried = new DataTransfer();
            carried.setData(DRAGGED, JSON.stringify(asked));
            const spot = view.spot({{ page: block.page, x: block.x + across, y: block.y + down }});
            const at = {{ clientX: pages.left + spot.left, clientY: pages.top + spot.top, bubbles: true, cancelable: true, dataTransfer: carried, shiftKey }};
            const over = new DragEvent('dragover', at);
            view.pages.dispatchEvent(over);
            view.pages.dispatchEvent(new DragEvent('drop', at));
            return over.defaultPrevented;
        }};
        const puts = [];
        view.onPut = (put) => puts.push(put);
        const field = (name) => ({{ name: 'insert-field', args: {{ name, type: 'text', width: 3200, height: 960 }} }});
        const taken = drop(blocks[1], 20 * 64, 300, field('inline'), false);
        drop(blocks[1], 100 * 64, 30 * 64, field('floats'), true);
        const arabic = view.ask('blocks').find((block) => /[\u0600-\u06ff]/.test(block.text));
        drop(arabic, -150 * 64, 40 * 64, {{ ...field('rtl'), float: true }}, false);
        const stray = new DataTransfer();
        stray.setData('text/plain', 'not for these pages');
        const ignored = new DragEvent('dragover', {{ bubbles: true, cancelable: true, dataTransfer: stray }});
        view.pages.dispatchEvent(ignored);
        const fields = view.ask('fields');
        const told = (name) => {{ const found = fields.find((one) => one.name === name); return found && [Math.round(found.x / 64), Math.round(found.y / 64), found.id.length, found.height, found.floats]; }};
        const second = view.ask('blocks')[1];
        const made = puts.map((put) => [put.name, put.changed, fields.find((one) => one.id === put.id)?.name]);
        return {{ made, taken, ignored: ignored.defaultPrevented, count: fields.length, texts: view.ask('blocks').map((block) => block.text),
            inline: told('inline'), floats: told('floats'), rtl: told('rtl'),
            wanted: [Math.round((second.x + 100 * 64 - 1600) / 64), Math.round((blocks[1].y + 30 * 64 - told('floats')[3] / 2) / 64)],
            wantedRtl: [Math.round((arabic.x - 150 * 64 - 1600) / 64), Math.round((arabic.y + 40 * 64 - told('rtl')[3] / 2) / 64)], line: Math.round(second.y / 64) }};
    }}""")
    near = lambda got, want: got is not None and abs(got[0] - want[0]) <= 1 and abs(got[1] - want[1]) <= 1
    # An editor for a contract that is the pages of a PDF: nothing is written, fields are put on
    # what is there, filled, and taken away by the erase key.
    pdf = browser.new_page(viewport={'width': 1100, 'height': 700})
    pdf.on('pageerror', lambda e: faults.append(str(e)))
    pdf.goto(url.replace('index.html', 'element.html?profile=pages'))
    pdf.wait_for_function("window.heard.includes('ready')")
    pdf.evaluate(f"{view}.focus()")
    pdf.keyboard.type('written?')
    pdf.keyboard.press('Enter')
    placed = pdf.evaluate(f"""(() => {{
        const view = {view};
        const written = view.ask('blocks').map((block) => block.text);
        view.putAt(0, 20 * 64 + 4608, 30 * 64 + 4608, {{ name: 'insert-field', args: {{ id: 'sig', name: 'Signature', type: 'text', width: 6400, height: 1280 }}, float: true }});
        view.run('set-field', {{ id: 'sig', value: 'Ann' }});
        const field = view.ask('fields')[0];
        const pages = view.pages.getBoundingClientRect();
        const spot = view.spot({{ page: field.page, x: field.x + field.width / 2, y: field.y + field.height / 2 }});
        return {{ written, fields: view.ask('fields').map((one) => [one.id, one.value, one.floats]), at: [pages.left + spot.left, pages.top + spot.top] }};
    }})()""")
    pdf.mouse.move(placed['at'][0], placed['at'][1])
    corners = pdf.evaluate("(() => { const f = document.querySelector('.ed-field.ed-hover'); return f ? [...f.querySelectorAll('i')].filter((i) => getComputedStyle(i).display !== 'none').length : null; })()")
    se = pdf.evaluate("(() => { const r = document.querySelector('.ed-field.ed-hover i[data-at=se]').getBoundingClientRect(); return [r.left + r.width / 2, r.top + r.height / 2]; })()")
    wide = pdf.evaluate(f"{view}.ask('fields')[0].width")
    pdf.mouse.move(se[0], se[1])
    pdf.mouse.down()
    pdf.mouse.move(se[0] + 30, se[1] + 10, steps=5)
    pdf.mouse.up()
    wider = pdf.evaluate(f"{view}.ask('fields')[0].width")
    check('a field floating on the pages of a PDF has its four corners under the mouse, and one draws it larger', corners == 4 and wider > wide, (corners, wide, wider))
    pdf.mouse.click(placed['at'][0], placed['at'][1])
    pdf.keyboard.press('Delete')
    left_over = pdf.evaluate(f"[({view}.ask('fields') ?? []).length, {view}.ask('blocks').length]")
    check('an editor for the pages of a PDF writes nothing, puts fields on them, fills them and takes them away',
          placed['written'] == [''] and placed['fields'] == [['sig', 'Ann', True]] and left_over == [0, 1], (placed, left_over))
    pdf.close()
    # Text set in two columns: the blocks of a page stand in two places across, a click in the
    # second column puts the caret in its text, and the keys go down one column and on to the next.
    cols = browser.new_page(viewport={'width': 1100, 'height': 900})
    cols.on('pageerror', lambda e: faults.append(str(e)))
    cols.goto(url.replace('index.html', 'element.html'))
    cols.wait_for_function("window.heard.includes('ready')")
    two = cols.evaluate(f"""(async () => {{
        const view = {view};
        view.bring(Array.from({{ length: 90 }}, (_, at) => `<p>line ${{at}}</p>`).join(''));
        const one = view.state.pages;
        view.run('set-page', {{ 'page-columns': 2 }});
        view.host.scrollTop = 0;
        await {settle};
        const blocks = view.ask('blocks').filter((block) => block.page === 0);
        const lefts = [...new Set(blocks.map((block) => block.x))].sort((a, b) => a - b);
        // The second column is the one the text does not start in, whichever side that is.
        const other = lefts.find((left) => left !== blocks[0].x);
        const far = blocks.find((block) => block.x === other);
        const pages = view.pages.getBoundingClientRect();
        const spot = view.spot({{ page: 0, x: far.x + 64, y: far.y + 320 }});
        return {{ one, pages: view.state.pages, lefts: lefts.length, first: blocks[0].text, far: far.text, at: [pages.left + spot.left, pages.top + spot.top],
            last: blocks.filter((block) => block.x === blocks[0].x).pop().text }};
    }})()""")
    cols.mouse.click(two['at'][0], two['at'][1])
    cols.keyboard.type('X')
    cols.keyboard.press('ArrowUp')
    cols.keyboard.type('Y')
    typed = cols.evaluate(f"{view}.ask('blocks').filter((block) => /[XY]/.test(block.text)).map((block) => block.text.replace(/[^XY]/g, '') + ' ' + block.text.replace(/[XY]/g, ''))")
    check('text is set in columns side by side, a click lands in the column it is on, and a key up from the top of one goes to the foot of the one before',
          two['lefts'] == 2 and two['pages'] < two['one'] and two['first'] == 'line 0' and len(typed) == 2 and typed[1] == 'X ' + two['far'] and typed[0] == 'Y ' + two['last'], (two, typed))
    cols.close()
    # An editor that offers less: what it does not offer is neither run, nor made by typing, nor
    # pasted in as such — a table comes in as the blocks of its cells — and its bar greys it.
    less = browser.new_page(viewport={'width': 1100, 'height': 700})
    less.on('pageerror', lambda e: faults.append(str(e)))
    less.goto(url.replace('index.html', 'element.html?profile=plain&toolbar'))
    less.wait_for_function("window.heard.includes('ready')")
    less.evaluate(f"{view}.focus()")
    less.keyboard.type('# x')
    less.evaluate(settle)
    offered = less.evaluate("""() => ['table', 'bullets', 'quote', 'rule', 'bold', 'italic'].map((name) => document.querySelector(`.ed-bar [data-item="${name}"]`).disabled)""")
    brought_in = less.evaluate(f"""(() => {{
        const view = {view};
        view.run('insert-table', {{ rows: 1, cols: 1 }});
        view.run('split-block');
        const done = view.bring('<h2>Title</h2><ul><li>item</li></ul><table><tr><td>c1</td><td><b>c2</b></td></tr></table><blockquote><p>said</p></blockquote>');
        const blocks = view.ask('blocks');
        return {{ done, texts: blocks.map((block) => block.text), kinds: [...new Set(blocks.map((block) => block.kind))], cells: (view.ask('cells') ?? []).length, html: view.html() }};
    }})()""")
    check('an editor that offers less runs, types and takes in only what it offers',
          offered == [True, True, True, True, False, False] and brought_in['done'] and brought_in['texts'] == ['# x', 'Title', 'item', 'c1', 'c2', 'said']
          and brought_in['kinds'] == ['paragraph'] and brought_in['cells'] == 0 and '<b>c2</b>' in brought_in['html'] and '<ul' not in brought_in['html'] and '<blockquote' not in brought_in['html'], (offered, brought_in))
    less.close()
    # What is dragged runs only what puts something in; a thing that floats where it fell is taken
    # back by one step; several commands are made one step by the application.
    guarded = page.evaluate(f"""async () => {{
        const {{ DRAGGED }} = await import('./editor.js');
        const view = {view};
        const pages = view.pages.getBoundingClientRect();
        const block = view.ask('blocks')[1];
        const spot = view.spot({{ page: block.page, x: block.x + 640, y: block.y + 320 }});
        const drop = (asked) => {{
            const carried = new DataTransfer();
            carried.setData(DRAGGED, JSON.stringify(asked));
            view.pages.dispatchEvent(new DragEvent('drop', {{ clientX: pages.left + spot.left, clientY: pages.top + spot.top, bubbles: true, cancelable: true, dataTransfer: carried }}));
        }};
        const before = view.ask('blocks').length;
        drop({{ name: 'remove-block', args: {{}} }});
        drop({{ name: 'split-block', args: {{}} }});
        const kept = view.ask('blocks').length === before;
        const fields = () => (view.ask('fields') ?? []).length;
        const had = fields();
        drop({{ name: 'insert-field', args: {{ name: 'once', type: 'text', width: 3200, height: 960 }}, float: true }});
        const made = fields() - had;
        view.undo();
        const undone = fields() - had;
        const texts = () => view.ask('blocks').map((one) => one.text).join('|');
        const was = texts();
        view.together(() => {{ view.run('split-block'); view.run('insert-text', {{ text: 'joined' }}); view.run('split-block'); }});
        const grown = view.ask('blocks').length;
        view.undo();
        return {{ kept, made, undone, grown: grown - before, back: texts() === was }};
    }}""")
    check('a thing dragged runs only what puts something in, floats in one step, and several commands are one step where the application says',
          guarded == {'kept': True, 'made': 1, 'undone': 0, 'grown': 2, 'back': True}, guarded)
    # A picture's file dropped on a page floats where it fell, where the application wants that.
    fallen = page.evaluate(f"""async (written) => {{
        const view = {view};
        view.dropFloats = true;
        const bytes = Uint8Array.from(atob(written), (c) => c.charCodeAt(0));
        const file = new File([bytes], 'dot.png', {{ type: 'image/png' }});
        const carried = new DataTransfer();
        carried.items.add(file);
        const block = view.ask('blocks')[1];
        const pages = view.pages.getBoundingClientRect();
        const spot = view.spot({{ page: block.page, x: block.x + 120 * 64, y: block.y + 70 * 64 }});
        view.pages.dispatchEvent(new DragEvent('drop', {{ clientX: pages.left + spot.left, clientY: pages.top + spot.top, bubbles: true, cancelable: true, dataTransfer: carried }}));
        await new Promise((done) => setTimeout(done, 300));
        const image = (view.ask('images') ?? []).pop();
        return image && [image.floats, Math.round((image.x - block.x) / 64), Math.round((image.y - block.y) / 64)];
    }}""", 'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8DwHwAFBQIAX8jx0gAAAABJRU5ErkJggg==')
    check('a picture dropped on a page floats where it fell, where the application asks for that', fallen is not None and fallen[0] is True and abs(fallen[1] - 120) <= 1 and abs(fallen[2] - 70) <= 1, fallen)
    check('a field dragged from the application\'s list stands in the line where it is dropped, or floats there with the shift key, from either side',
          dropped['taken'] and not dropped['ignored'] and dropped['count'] == 3 and dropped['texts'][1].count('\ufffc') >= 1 and abs(dropped['inline'][1] - dropped['line']) <= 12 and abs(dropped['inline'][0] - 92) <= 6
          and not dropped['inline'][4] and all(dropped[name][4] and dropped[name][3] >= 960 for name in ('floats', 'rtl'))
          and near(dropped['floats'], dropped['wanted']) and near(dropped['rtl'], dropped['wantedRtl']) and dropped['floats'][2] == 36 and dropped['made'] == [['insert-field', True, 'inline'], ['insert-field', True, 'floats'], ['insert-field', True, 'rtl']] and not faults, (dropped, faults))


def regular_title_checks(browser, url):
    """Text of a title that is not bold stays so through HTML: this editor's own, and what Word and Google Docs write."""
    faults = []
    page = browser.new_page(viewport={'width': 1100, 'height': 900})
    page.on('pageerror', lambda e: faults.append(str(e)))
    page.goto(url.replace('index.html', 'plain.html'))
    page.wait_for_function('window.editor !== undefined')
    # A title whose last word was made plain and a clause whose whole title was, written as HTML
    # and brought again after the document's last block.
    kept = page.evaluate("""() => {
        const view = window.editor;
        view.run('insert-text', { text: 'Head rest' });
        view.run('set-heading', { level: 1 });
        const head = view.ask('blocks')[0].id;
        view.run('pick-block', { ref: head, from: 5, to: 9 });
        view.run('toggle-bold');
        view.run('pick-block', { ref: head, from: 9, to: 9 });
        view.run('split-block');
        view.run('insert-clause', { id: 'pay' });
        view.run('insert-text', { text: 'Pay' });
        const title = view.ask('blocks')[1].id;
        view.run('pick-block', { ref: title, from: 0, to: 3 });
        view.run('toggle-bold');
        const written = [view.htmlOf(head), view.htmlOf(title)];
        const done = view.bring(written.join(''), { after: true });
        const blocks = view.ask('blocks');
        const last = (text) => blocks.filter((block) => block.text === text).pop();
        const again = [view.htmlOf(last('Head rest').id), view.htmlOf(last('Pay').id)];
        const named = (html) => html.replace(/of=s:[^&"]*/, 'of=s:x');
        return { written, done, count: blocks.filter((block) => block.text === 'Pay').length, kinds: [last('Head rest').kind, last('Pay').kind],
                 same: [again[0] === written[0], named(again[1]) === named(written[1])], again };
    }""")
    regular = '<span style="font-weight:normal;">'
    check('text of a title and of a clause\'s title that is not bold says so in the HTML written, and is not bold when the HTML is brought again',
          kept['done'] is True and kept['count'] == 2 and kept['written'][0].endswith(f'>Head {regular}rest</span></h1>') and f'>{regular}Pay</span></h2>' in kept['written'][1]
          and kept['same'] == [True, True] and kept['kinds'][0] == 'heading' and kept['kinds'][1] != 'heading', kept)
    # What others write: Google Docs a weight of 400 on the words of a title, Word `normal` on the
    # title itself, and upright among slanted. A wrapper that says `normal` about everything — Docs
    # puts one around what it copies — leaves a title bold, as a browser shows it, and makes a
    # paragraph say nothing.
    foreign = page.evaluate("""() => {
        const view = window.editor;
        const html = '<h2><span style="font-weight:400">Docs title</span></h2>'
            + '<h1 style="font-weight:normal"><i>Word</i> <span style="font-style:normal">title</span></h1>'
            + '<b style="font-weight:normal"><h3>Wrapped title</h3><p><span style="font-weight:400">plain words</span></p></b>'
            + '<h4>Half <span style="font-weight:normal">regular</span>, <b>bold</b></h4>';
        const done = view.bring(html, { after: true });
        const blocks = view.ask('blocks');
        const of = (text) => view.htmlOf(blocks.find((block) => block.text === text).id).replaceAll(' dir="ltr"', '');
        return { done, docs: of('Docs title'), word: of('Word title'), wrapped: of('Wrapped title'), plain: of('plain words'), half: of('Half regular, bold') };
    }""")
    check('a title\'s text said to be of regular weight in the HTML of Word or Google Docs is not bold, and a title wrapped in something regular stays bold',
          foreign == {'done': True, 'docs': f'<h2>{regular}Docs title</span></h2>', 'word': f'<h1>{regular}<i>Word</i></span>{regular} title</span></h1>',
                      'wrapped': '<h3>Wrapped title</h3>', 'plain': '<p>plain words</p>', 'half': f'<h4>Half {regular}regular</span>, bold</h4>'} and not faults, (foreign, faults))
    page.close()


def one_cell_checks(browser, url):
    """A table of one cell stays a table through HTML — the document's, a clause's wording, what is picked across it — and words picked in its cell are words."""
    faults = []
    page = browser.new_page(viewport={'width': 1100, 'height': 900})
    page.add_init_script(CLIPBOARD)
    page.on('pageerror', lambda e: faults.append(str(e)))
    page.goto(url.replace('index.html', 'plain.html'))
    page.wait_for_function('window.editor !== undefined')
    # A table of one cell between two paragraphs: written whole, picked from outside it, and
    # picked inside its cell.
    read = page.evaluate("""() => {
        const view = window.editor;
        const { Request, MOTION } = window.wire;
        view.run('insert-text', { text: 'Before' });
        view.run('insert-table', { rows: 1, cols: 1 });
        view.run('insert-text', { text: 'only cell' });
        view.send(new Request().press(MOTION.docEnd, false));
        view.run('insert-text', { text: 'After' });
        const block = (text) => view.ask('blocks').find((found) => found.text === text).id;
        const plain = (html) => html.replace(/ dir="(ltr|rtl)"/g, '');
        const whole = plain(view.html());
        const across = plain(view.htmlOf(block('Before'), block('After')));
        view.send(view.request().run('pick-block', { ref: block('only cell'), from: 0, to: 4 }));
        const some = plain(view.engine.picked_html());
        const all = plain(view.htmlOf(block('only cell')));
        return { whole, across, some, all, cells: view.ask('cells').length };
    }""")
    table = '<table><tr><td><p>only cell</p></td></tr></table>'
    check('a table of one cell is a table in the document\'s HTML and in what is picked across it; words picked in its cell are words',
          read == {'whole': f'<p>Before</p>{table}<p>After</p>', 'across': f'<p>Before</p>{table}<p>After</p>', 'some': '<p>only</p>', 'all': '<p>only cell</p>', 'cells': 1}, read)
    # The document's HTML and what was picked across the table, each brought after the end: a
    # table of one cell each time, not a paragraph.
    again = page.evaluate("""() => {
        const view = window.editor;
        const block = (text) => view.ask('blocks').find((found) => found.text === text).id;
        const tables = () => (view.html().match(/<table/g) ?? []).length;
        const across = view.htmlOf(block('Before'), block('After'));
        const done = [view.bring(view.html(), { after: true }), tables(), view.bring(across, { after: true }), tables()];
        return { done, cells: view.ask('cells').length, text: view.text() };
    }""")
    once = 'Before\nonly cell\nAfter'
    check('brought again — the whole document, and what was picked across the table — it is a table of one cell, not a paragraph',
          again == {'done': [True, 2, True, 3], 'cells': 3, 'text': '\n'.join([once] * 3)}, again)
    # As in Word and Google Docs: all the cell's words picked inside it are words; picked with what is around it, the table.
    copied = page.evaluate("""() => {
        const view = window.editor;
        const { Request, MOTION } = window.wire;
        const block = (text) => view.ask('blocks').find((found) => found.text === text).id;
        const copy = () => {
            const data = new DataTransfer();
            document.querySelector('.ed-input').dispatchEvent(new ClipboardEvent('copy', { clipboardData: data, cancelable: true }));
            return data;
        };
        const paste = (data) => {
            view.send(new Request().press(MOTION.docEnd, false));
            document.querySelector('.ed-input').dispatchEvent(new ClipboardEvent('paste', { clipboardData: data, cancelable: true }));
        };
        const cells = () => view.ask('cells').length;
        view.send(view.request().run('pick-block', { ref: block('only cell'), from: 9, to: 9 }).press(MOTION.lineStart, true));
        const words = copy();
        const before = cells();
        paste(words);
        const fromWords = [cells() - before, view.ask('blocks').at(-1).text];
        view.send(new Request().press(MOTION.docStart, false).press(MOTION.docEnd, true));
        const whole = copy();
        const was = cells();
        paste(whole);
        return { words: words.getData('text/html').replace(/ dir="(ltr|rtl)"/g, ''), fromWords, table: /<table/.test(whole.getData('text/html')), fromWhole: cells() - was };
    }""")
    check('every word of a table of one cell picked inside it is copied and pasted as words; picked with what is around it, as the table',
          copied['words'].endswith('<p>only cell</p>') and '<table' not in copied['words'] and copied['fromWords'][0] == 0
          and copied['table'] and copied['fromWhole'] >= 1, copied)
    page.close()
    # A clause whose body is a table of one cell, a paragraph and a table of one cell: read as a
    # wording and put back, both are tables still.
    page = browser.new_page(viewport={'width': 1100, 'height': 900})
    page.on('pageerror', lambda e: faults.append(str(e)))
    page.goto(url.replace('index.html', 'plain.html'))
    page.wait_for_function('window.editor !== undefined')
    put = page.evaluate("""async () => {
        const view = window.editor;
        const { Request, MOTION } = window.wire;
        const table = (text) => { view.run('insert-table', { rows: 1, cols: 1 }); view.run('insert-text', { text }); };
        view.run('insert-text', { text: 'Before' });
        view.run('split-block'); view.run('split-block');
        view.run('insert-text', { text: 'After' });
        view.send(new Request().press(MOTION.up, false));
        view.run('insert-clause', { id: 'w', optional: true });
        view.run('insert-text', { text: 'Title' });
        view.send(new Request().press(MOTION.down, false));
        view.run('insert-text', { text: 'one' });
        table('last cell');
        view.send(new Request().press(MOTION.up, false).press(MOTION.up, false));
        table('first cell');
        await view.whenComplete();
        const stands = () => ({ text: view.text(), clauses: view.ask('clauses').map((clause) => clause.text), cells: view.ask('cells').length });
        const made = stands();
        const html = view.clauseHtml('w');
        const done = view.putClauseWording(html, { id: 'w' });
        const once = stands();
        const same = view.clauseHtml('w') === html;
        // A wording that is a table of one cell and nothing else.
        const only = view.putClauseWording('<table><tr><td><p>alone</p></td></tr></table>', { id: 'w' });
        const alone = stands();
        const kept = view.clauseHtml('w');
        view.putClauseWording(kept, { id: 'w' });
        return { made, tables: (html.match(/<table/g) ?? []).length, starts: html.slice(0, 6), done, once, same, only, alone, kept: (kept.match(/<table/g) ?? []).length, twice: stands() };
    }""")
    check('a clause\'s wording with tables of one cell is read with them as tables and put back as it was',
          put['made']['cells'] == 2 and put['made']['clauses'] == ['first cell\none\nlast cell'] and put['tables'] == 2 and put['starts'] == '<table' and put['done'] is True
          and put['once'] == put['made'] and put['same'] is True, put)
    check('a wording that is one table of one cell and no more is read as that table and put back as it',
          put['only'] is True and put['alone']['cells'] == 1 and put['kept'] == 1 and put['twice'] == put['alone'] and not faults, (put, faults))
    page.close()


WORD_SHEET = """<html xmlns:o="urn:schemas-microsoft-com:office:office" xmlns:w="urn:schemas-microsoft-com:office:word" xmlns="http://www.w3.org/TR/REC-html40">
<head><meta http-equiv=Content-Type content="text/html; charset=utf-8"><meta name=Generator content="Microsoft Word 15">
<style><!--
 /* Font Definitions */
 @font-face {font-family:"Cambria Math"; panose-1:2 4 5 3 5 4 6 3 2 4; mso-font-charset:0; mso-generic-font-family:roman;}
 @font-face {font-family:"Calibri Light"; panose-1:2 15 3 2 2 2 4 3 2 4;}
 /* Style Definitions */
 p.MsoNormal, li.MsoNormal, div.MsoNormal {mso-style-unhide:no; mso-style-qformat:yes; mso-style-parent:""; margin:0in; mso-pagination:widow-orphan; font-size:11.0pt; font-family:"Calibri",sans-serif; mso-fareast-font-family:Calibri;}
 h1 {mso-style-priority:9; mso-style-qformat:yes; mso-style-link:"Heading 1 Char"; mso-style-next:Normal; margin-top:12.0pt; margin-right:0in; margin-bottom:0in; margin-left:0in; page-break-after:avoid; mso-outline-level:1; font-size:16.0pt; font-family:"Calibri Light",sans-serif; color:#2F5496; font-weight:normal;}
 a:link, span.MsoHyperlink {mso-style-priority:99; color:#0563C1; text-decoration:underline;}
 span.Heading1Char {mso-style-name:"Heading 1 Char"; mso-style-link:"Heading 1"; font-family:"Calibri Light",sans-serif; color:#2F5496;}
 span.Stress {mso-style-name:Stress; color:green;}
 span.BoldRun {mso-style-name:BoldRun; mso-style-unhide:no; font-weight:bold;}
 span.Stress {mso-style-name:Stress; color:red; font-style:italic;}
 p.Middle, li.Middle, div.Middle {mso-style-name:Middle; margin:0in; text-align:center; font-size:11.0pt; font-family:"Calibri",sans-serif;}
 .MsoChpDefault {mso-style-type:export-only; mso-default-props:yes; font-family:"Calibri",sans-serif;}
 @page WordSection1 {size:8.5in 11.0in; margin:1.0in 1.0in 1.0in 1.0in; mso-header-margin:.5in;}
 div.WordSection1 {page:WordSection1;}
 /* List Definitions */
 @list l0 {mso-list-id:1; mso-list-type:hybrid; mso-list-template-ids:1 2 3;}
 @list l0:level1 {mso-level-number-format:bullet; mso-level-text:\\F0B7; mso-level-tab-stop:none; text-indent:-.25in; font-family:Symbol;}
 ol {margin-bottom:0in;}
--></style></head>
<body lang=EN-US style='tab-interval:.5in;word-wrap:break-word'>
<!--StartFragment-->
<h1>Regular heading<o:p></o:p></h1>
<p class=MsoNormal>Plain, <span class=BoldRun>bold by class</span>, <span class=Stress>red by class</span>, <span class=Stress style='color:#0000FF;font-style:normal'>blue of itself</span><o:p></o:p></p>
<p class=Middle>In the middle<o:p></o:p></p>
<!--EndFragment-->
</body></html>"""

DOCS_SHEET = """<html><head><meta content="text/html; charset=UTF-8" http-equiv="content-type"><style type="text/css">@import url(HOST/hostile-fonts.css?kit=abc);ol{margin:0;padding:0}table td,table th{padding:0}.c2{color:#ff0000;font-weight:700;text-decoration:none;vertical-align:baseline;font-size:11pt;font-family:"Arial";font-style:normal}.c0{padding-top:0pt;padding-bottom:0pt;line-height:1.15;orphans:2;widows:2;text-align:left}.c4{font-style:italic;text-decoration:underline}.c5{text-align:center}.c6{background-color:#ffff00}.c3{background-color:#ffffff;max-width:468pt;padding:72pt 72pt 72pt 72pt}.title{padding-top:0pt;color:#000000;font-size:26pt;padding-bottom:3pt;font-family:"Arial";line-height:1.15;page-break-after:avoid;orphans:2;widows:2;text-align:left}h2{padding-top:18pt;color:#000000;font-size:16pt;padding-bottom:6pt;font-family:"Arial";line-height:1.15;page-break-after:avoid;font-weight:400;orphans:2;widows:2;text-align:left}</style></head><body class="c3 doc-content"><h2 class="c0" id="h.abc"><span>Docs heading</span></h2><p class="c0 c5"><span class="c2">Red bold</span><span> then </span><span class="c4">slanted underlined</span><span> then </span><span class="c6">marked</span></p></body></html>"""


def sheet_checks(browser, url):
    """Looks that pasted HTML says in a style sheet of its own, by a kind of element or a class, are read; the sheet touches nothing of the page."""
    faults = []
    asked = []
    page = browser.new_page(viewport={'width': 1100, 'height': 900})
    page.on('pageerror', lambda e: faults.append(str(e)))
    page.goto(url.replace('index.html', 'plain.html'))
    page.wait_for_function('window.editor !== undefined')
    page.on('request', lambda request: asked.append(request.url))
    host = url.rsplit('/shell/', 1)[0]
    OF = """(html) => {
        const view = window.editor;
        const done = view.bring(html, { after: true });
        const blocks = view.ask('blocks').filter((block) => block.text);
        return { done, html: blocks.map((block) => view.htmlOf(block.id).replaceAll(' dir="ltr"', '')), kinds: blocks.map((block) => block.kind) };
    }"""
    # What Word puts on a clipboard: a title its sheet alone makes regular and gives a colour, a
    # run made bold by its class, one coloured by its class — by the later of two rules — and one
    # that says a colour of its own.
    word = page.evaluate(OF, WORD_SHEET)
    title, words, middle = (word['html'] + ['', '', ''])[:3]
    run = lambda html, text: next((part for part in re.findall(r'<span style="[^"]*">(?:<[bi]>)*[^<]*', html) if part.endswith(text)), '')
    check('a title Word made regular in its style sheet alone comes in regular, in the sheet\'s colour',
          word['done'] is True and word['kinds'][0] == 'heading' and title.startswith('<h1') and 'font-weight:normal' in title and 'color:#2f5496' in title and '<b>' not in title, word)
    check('a run Word made bold by its class is bold, one coloured by its class has the colour of the later rule, and what a run says itself stands',
          '<b>bold by class</b>' in words and '<b>' not in words.replace('<b>bold by class</b>', '')
          and 'color:#ff0000' in run(words, 'red by class') and '<i>' in run(words, 'red by class')
          and 'color:#0000ff' in run(words, 'blue of itself') and '<i>' not in run(words, 'blue of itself')
          and "font-family:'Calibri'" in words and 'text-align:center' in middle, word)
    # What Google Docs writes of a document: looks by classes of a letter and a number, a title
    # of regular weight by a rule about titles, and a sheet of fonts to fetch.
    docs = page.evaluate(OF, DOCS_SHEET.replace('HOST', host))
    title, words = (docs['html'][-2:] + ['', ''])[:2]
    check('looks Google Docs says by class are read: a regular title, red bold words, slanted underlined ones, marked ones, the middle',
          docs['done'] is True and title.startswith('<h2') and 'font-weight:normal' in title and '<b>' not in title
          and 'color:#ff0000' in run(words, 'Red bold') and '<b>' in run(words, 'Red bold')
          and '<i><u>slanted underlined</u></i>' in words and 'background-color:#ffff00' in run(words, 'marked') and 'text-align:center' in words, docs)
    # A sheet that would hide the page and fetch another, in what is pasted: read as text, it is
    # never the page's — nothing hidden, no sheet more, nothing asked of anyone.
    hostile = page.evaluate("""(html) => {
        const view = window.editor;
        const seen = () => ({ body: getComputedStyle(document.body).display, html: getComputedStyle(document.documentElement).display,
            page: getComputedStyle(document.querySelector('.ed-page')).display, ink: getComputedStyle(document.body).color,
            sheets: document.styleSheets.length, written: document.querySelectorAll('style, link').length });
        const before = seen();
        const done = view.bring(html, { after: true });
        const garbage = ['{', '}}}{{{', '@', '@import', 'p{', 'p{color', '/*', ';;;', 'p}{color:red', '@media x{p{color:red}', '{'.repeat(5000), 'p{color:red}'.repeat(5000)];
        const through = garbage.map((css) => view.bring(`<style>${css}</style><p>kept</p>`, { after: true }));
        return { before, after: seen(), done, through, last: view.ask('blocks').filter((block) => block.text).map((block) => block.text).slice(-13) };
    }""", f'<style>@import url({host}/hostile-import.css); @import "{host}/hostile-quoted.css"; body{{display:none}} html, body, div, canvas, .ed-page {{display:none !important; color:red; background:url({host}/hostile-behind.png)}} '
          f'@font-face {{font-family:x; src:url({host}/hostile-font.woff)}} p{{color:red; background:url({host}/hostile-p.png)}}</style>'
          f'<link rel="stylesheet" href="{host}/hostile-link.css"><p>Hostile words</p>')
    page.wait_for_timeout(500)
    check('a hostile style sheet in what is pasted hides nothing of the page, adds no sheet to it and fetches nothing; a sheet that cannot be read stops nothing',
          hostile['done'] is True and hostile['before'] == hostile['after'] and hostile['after']['body'] != 'none' and hostile['after']['page'] != 'none'
          and hostile['through'] == [True] * 12 and hostile['last'] == ['Hostile words'] + ['kept'] * 12
          and not [address for address in asked if 'hostile' in address] and not faults, (hostile, asked, faults))
    page.close()


def sections_word():
    """A Word file of two sections, as Word keeps them: an A4 page that shows "Foot" at its foot, then a landscape one that counts its pages from 5 in Roman numerals, in the middle of a foot of its own."""
    import io, zipfile
    w = 'xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"'
    portrait = '<w:sectPr><w:footerReference w:type="default" r:id="rIdF1"/><w:pgSz w:w="11906" w:h="16838"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440" w:header="720" w:footer="720" w:gutter="0"/></w:sectPr>'
    wide = '<w:sectPr><w:footerReference w:type="default" r:id="rIdF2"/><w:pgSz w:w="16838" w:h="11906" w:orient="landscape"/><w:pgMar w:top="1000" w:right="1440" w:bottom="1440" w:left="1440" w:header="720" w:footer="720" w:gutter="0"/><w:pgNumType w:fmt="lowerRoman" w:start="5"/></w:sectPr>'
    body = f'<w:p><w:r><w:t>Upright</w:t></w:r></w:p><w:p><w:pPr>{portrait}</w:pPr></w:p><w:p><w:r><w:t>On its side</w:t></w:r></w:p>{wide}'
    foot = lambda inner: f'<?xml version="1.0" encoding="UTF-8"?><w:ftr {w}>{inner}</w:ftr>'
    files = {
        '[Content_Types].xml': '<?xml version="1.0" encoding="UTF-8"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/></Types>',
        '_rels/.rels': '<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>',
        'word/_rels/document.xml.rels': '<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rIdF1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/footer" Target="footer1.xml"/><Relationship Id="rIdF2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/footer" Target="footer2.xml"/></Relationships>',
        'word/document.xml': f'<?xml version="1.0" encoding="UTF-8"?><w:document {w}><w:body>{body}</w:body></w:document>',
        'word/footer1.xml': foot('<w:p><w:r><w:t>Foot</w:t></w:r></w:p>'),
        'word/footer2.xml': foot('<w:p><w:r><w:t>Foot</w:t></w:r></w:p><w:p><w:pPr><w:jc w:val="center"/></w:pPr><w:r><w:t xml:space="preserve">Page </w:t></w:r><w:fldSimple w:instr=" PAGE "><w:r><w:t>5</w:t></w:r></w:fldSimple></w:p>'),
    }
    out = io.BytesIO()
    with zipfile.ZipFile(out, 'w') as made:
        for name, text in files.items():
            made.writestr(name, text)
    return base64.b64encode(out.getvalue()).decode()


def sections_checks(browser, url):
    """Pages of other sizes, sides, margins and numbers in one document (ADR 0068): set up for a page, from a page on, for a section; shown each on its own sheet in the middle of the widest, found by a click, drawn small, fitted, numbered, taken back, copied with what they say, read from a Word file."""
    faults = []
    page = browser.new_page(viewport={'width': 1100, 'height': 900})
    page.on('pageerror', lambda e: faults.append(str(e)))
    page.goto(url)
    page.wait_for_function('window.editor !== undefined')
    pt = 96 / 72
    page.keyboard.type('one')
    page.keyboard.press('Enter')
    page.keyboard.type('two')
    page.keyboard.press('Enter')
    page.keyboard.type('three')
    # A section at the start of the last block, and one at the start of the one before.
    page.keyboard.press('Home')
    page.evaluate("window.editor.run('insert-section')")
    page.keyboard.press('ArrowUp')
    page.keyboard.press('Home')
    page.evaluate("window.editor.run('insert-section')")
    sides = lambda: page.evaluate("window.editor.ask('pages').map((one) => [one.width / 64, one.height / 64, one.orientation])")
    check("a section break starts a page: three pages of the document's A4", sides() == [[595, 842, 'portrait']] * 3, sides())
    done = page.evaluate("window.editor.pageSetup({ 'page-width': 842 * 64, 'page-height': 595 * 64 }, { apply: 'page', page: 1 })")
    check('the second page alone is turned on its side', done is True and sides() == [[595, 842, 'portrait'], [842, 595, 'landscape'], [595, 842, 'portrait']], sides())
    done = page.evaluate("window.editor.pageSetup({ 'page-width': 612 * 64, 'page-height': 792 * 64 }, { apply: 'from', page: 2 })")
    check('from the third page on the pages are Letter', done is True and sides() == [[595, 842, 'portrait'], [842, 595, 'landscape'], [612, 792, 'portrait']], sides())
    shown = page.evaluate("""() => {
        const view = window.editor;
        view.revealPage(0);
        view.setZoom(0.3);
        const area = view.pages.getBoundingClientRect();
        const each = [0, 1, 2].map((n) => {
            const element = document.querySelector(`.ed-page[data-page="${n}"]`);
            const box = element?.getBoundingClientRect();
            return box && { left: Math.round(box.left - area.left), top: Math.round(box.top - area.top), width: Math.round(box.width), height: Math.round(box.height), at: Math.round(view.pageTop(n)) };
        });
        return { each, wide: Math.round(area.width), scale: view.scale };
    }""")
    each, scale = shown['each'], shown['scale']
    near = lambda a, b: abs(a - b) <= 1.5
    check('each page is as large as its sheet and stands in the middle of the widest, where pageTop says',
          None not in each and near(shown['wide'], 842 * scale)
          and all(near(one['width'], w * scale) and near(one['height'], h * scale) and near(one['left'], (842 - w) * scale / 2) and near(one['top'], one['at'])
                  for one, (w, h) in zip(each, [(595, 842), (842, 595), (612, 792)])) and near(each[1]['top'], each[0]['top'] + 842 * scale + 16) and near(each[2]['top'], each[1]['top'] + 595 * scale + 16), shown)
    # A click on the words of the landscape page finds them there, and one on the Letter page its own.
    for text in ['two', 'three']:
        one = page.evaluate("""(text) => {
            const view = window.editor;
            const block = view.ask('blocks').find((found) => found.text === text);
            view.revealPage(block.page);
            const box = view.boxOf({ page: block.page, x: block.x, y: block.y, width: 0, height: 0 });
            return { page: block.page, x: block.x, box };
        }""", text)
        page.mouse.click(one['box']['left'] + 12 * scale, one['box']['top'] + 6 * scale)
        caret = page.evaluate('window.editor.state.caret')
        check(f'a click on the words of page {one["page"] + 1} puts the caret there, as far in as clicked',
              caret and caret['page'] == one['page'] and abs(caret['x'] - (one['x'] + 12 * 64)) < 5 * 64, (one, caret))
    page.evaluate('window.editor.revealPage(1)')
    ink = page.evaluate(INK, 1)
    check("the landscape page's words start at its own margin", ink and near(ink['left'], 72 * scale), ink)
    small = page.evaluate("""() => {
        const view = window.editor;
        return [0, 1, 2].map((n) => { const canvas = document.createElement('canvas'); view.thumbnail(n, canvas, 120); return Math.round(parseFloat(canvas.style.height)); });
    }""")
    check('a page drawn small has its own shape', small == [round(120 * 842 / 595), round(120 * 595 / 842), round(120 * 792 / 612)], small)
    fitted = page.evaluate("""() => {
        const view = window.editor;
        view.fitWidth();
        return { wide: view.pageWidth, room: view.host.clientWidth - 2 * view.gaps.side };
    }""")
    check('fitting the width fits the widest page', abs(fitted['wide'] - fitted['room']) < 2, fitted)
    page.evaluate('window.editor.setZoom(0.5)')
    # The landscape page's section counts its pages again from 1, in Roman numerals, at the middle of its foot.
    numbered = page.evaluate("""() => {
        const view = window.editor;
        const done = view.pageSetup({ 'page-numbers': 'foot-center', 'page-number-start': 1, 'page-number-digits': 'roman' }, { apply: 'section', page: 1 });
        return { done, pages: view.ask('pages').map((one) => [one.shown, one.numbers.place, one.numbers.digits]) };
    }""")
    check('a section counts its pages again in its own digits, and the next goes on from it', numbered['done'] is True
          and numbered['pages'] == [[1, 'none', 'latin'], [1, 'foot-center', 'roman'], [2, 'none', 'latin']], numbered)
    page.evaluate('window.editor.revealPage(1)')
    foot = page.evaluate(INK, 1)
    scale = page.evaluate('window.editor.scale')
    check('the number is drawn at the foot of the landscape page, under its text', foot and foot['bottom'] > (595 - 72) * scale and foot['bottom'] < 595 * scale, foot)
    undone = page.evaluate("""() => { window.editor.undo(); return window.editor.ask('pages').map((one) => one.numbers.place); }""")
    check('undo takes the numbers back', undone == ['none', 'none', 'none'], undone)
    # What is copied says its sections; put in again, the pages are as they were.
    page.keyboard.press('Control+a')
    copied = page.evaluate("""() => {
        const view = window.editor;
        const html = view.engine.picked_html();
        view.run('delete-backward');
        const emptied = view.ask('pages').length;
        const done = view.bring(html, { after: true });
        return { html, emptied, done, pages: view.ask('pages').map((one) => [one.width / 64, one.height / 64]) };
    }""")
    check('copied blocks carry their sections, and put in again make the same pages', 'section=1' in copied['html'] and 'page-width=53888' in copied['html']
          and copied['emptied'] == 1 and copied['pages'][-3:] == [[595, 842], [842, 595], [612, 792]], copied)
    page.close()
    # A Word file of two sections: the first's sheet is the document's, the second a page of its own.
    word = browser.new_page(viewport={'width': 1100, 'height': 900})
    word.on('pageerror', lambda e: faults.append(str(e)))
    word.goto(url)
    word.wait_for_function('window.editor !== undefined')
    read = word.evaluate("""async (packed) => {
        const view = window.editor;
        const done = await view.bringWord(Uint8Array.from(atob(packed), (letter) => letter.charCodeAt(0)), { sheet: true });
        return { done, pages: view.ask('pages').map((one) => [Math.round(one.width / 64), Math.round(one.height / 64), Math.round(one.top / 64), one.shown, one.numbers.place, one.numbers.digits, one.numbers.text]) };
    }""", sections_word())
    check("a Word file's sections come in: an upright A4 page, then a landscape page of another top margin counting from v in the middle of its foot",
          read['done'] is True and read['pages'] == [[595, 842, 72, 1, 'none', 'latin', '{page}'], [842, 595, 50, 5, 'foot-center', 'roman', 'Page {page}']], read)
    word.close()
    check('nothing went wrong on the pages', not faults, faults)


def word_contents_and_ends_checks(browser, url):
    """A Word file's table of contents comes in as this editor's own, its pages counted again; its letterhead, watermark and sheet colour lie under the text where Word draws them."""
    faults = []
    page = browser.new_page(viewport={'width': 900, 'height': 2400})
    page.on('pageerror', lambda e: faults.append(str(e)))
    def bring(name):
        page.goto(url)
        page.wait_for_function('window.editor !== undefined')
        return page.evaluate("""async (packed) => {
        const view = window.editor;
        const left = [];
        const done = await view.bringWord(Uint8Array.from(atob(packed), (letter) => letter.charCodeAt(0)), { sheet: true, left });
        for (let turn = 0; turn < 500 && !view.state.complete; turn += 1) {
            view.send(new window.wire.Request().layout(50));
        }
        return { done, left, lines: view.ask('blocks').filter((block) => block.ref).map((block) => [block.ref, block.text]), pages: view.state.pages };
    }""", base64.b64encode(word_files.FILES[name]() if isinstance(name, str) else name).decode())
    for name, said in [('contents-sdt-ar', 'المادة الأولى: التعريفات'), ('contents-field-en', 'Definitions'), ('contents-simple-en', 'Definitions')]:
        read = bring(name)
        check(f'{name}: the contents are the editor\'s own, a line a title, their pages counted again where Word\'s were stale',
              read['done'] is True and [ref for ref, _ in read['lines']] == [f'contents-{at}' for at in range(4)]
              and read['lines'][0][1] == f'{said}\t2' and [text.split('\t')[-1] for _, text in read['lines']] == ['2', '2', '3', '3'], read)
    # They are kept up to date when asked: a title added is a line more.
    grown = page.evaluate("""() => {
        const view = window.editor;
        view.run('add-block', { text: 'Appendix', ref: 'appendix' });
        view.run('pick-block', { ref: 'appendix' });
        view.run('set-heading', { level: 1 });
        view.contents();
        const blocks = view.ask('blocks');
        const first = blocks.findIndex((block) => block.ref === 'contents-0');
        return { lines: blocks.filter((block) => /^contents-/.test(block.ref ?? '')).map((block) => block.text), before: blocks[first - 1]?.text, texts: blocks.map((block) => block.text) };
    }""")
    check("a title added and the contents asked for again: a line more, for it, in the list that stands where Word's stood",
          len(grown['lines']) == 5 and grown['lines'][-1].startswith('Appendix\t') and grown['before'] == 'Contents' and not any('Right-click' in text for text in grown['texts']), grown)
    colour = lambda n, x, y: page.evaluate("""async ([n, x, y]) => {
        window.editor.revealPage(n);
        await new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done)));
        const canvas = document.querySelector(`.ed-page[data-page="${n}"] canvas`);
        const at = canvas.getContext('2d').getImageData(Math.round(x * canvas.width), Math.round(y * canvas.height), 1, 1).data;
        return [at[0], at[1], at[2]];
    }""", [n, x, y])
    near = lambda got, want: all(abs(a - b) < 30 for a, b in zip(got, want))
    green, white = (20, 90, 60), (255, 255, 255)
    read = bring('letterhead-ar')
    page.wait_for_timeout(300)
    check('a letterhead: the first page has its letterhead from the sheet\'s top, the others the line of words their head has',
          read['pages'] == 3 and near(colour(0, 0.5, 0.02), green) and near(colour(0, 0.02, 0.955), green) and near(colour(1, 0.5, 0.02), white), read)
    check('a band at the foot of every page, at the bottom of the sheet', all(near(colour(n, 0.5, 0.995), green) for n in range(3)))
    # Google Docs counts the band down from the top of its paragraph, which holds nothing else and is one line of its font tall.
    bring(word_files.letterhead(563))
    page.wait_for_timeout(300)
    gold = (200, 160, 40)
    check('a band at the foot counted down from its paragraph, as Google Docs writes it, is at the bottom of the sheet too, its gold line where the paragraph is one line tall',
          all(near(colour(n, 0.5, 0.995), green) for n in range(3)) and all(near(colour(n, 0.5, 0.968), gold) for n in (1, 2)),
          [(colour(n, 0.5, 0.995), colour(n, 0.5, 0.968)) for n in range(3)])
    sides = []
    for rtl in (False, True):
        bring(word_files.table_sides(rtl))
        sides.append(re.findall(r'<table[^>]*>', page.evaluate('window.editor.html()')))
    # Put into a document read from the right, a file read from the left keeps its tables' own sides.
    page.evaluate("async (packed) => { await window.editor.bringWord(Uint8Array.from(atob(packed), (letter) => letter.charCodeAt(0))); }",
                  base64.b64encode(word_files.table_sides(False)).decode())
    sides.append(sorted(re.findall(r'<table[^>]*>', page.evaluate('window.editor.html()'))))
    check("a Word table starts at the side it says, and at its page's where it says none",
          sides == [['<table dir="rtl">', '<table>'], ['<table>', '<table dir="rtl">'], ['<table dir="rtl">'] * 3 + ['<table>']], sides)
    read = bring('watermark-en')
    page.wait_for_timeout(300)
    marked = page.evaluate("""() => {
        window.editor.revealPage(0);
        const canvas = document.querySelector('.ed-page[data-page="0"] canvas');
        const data = canvas.getContext('2d').getImageData(0, 0, canvas.width, canvas.height).data;
        let red = 0, dark = 0;
        for (let y = Math.round(canvas.height * 0.3); y < canvas.height * 0.5; y += 1) for (let x = Math.round(canvas.width * 0.4); x < canvas.width * 0.6; x += 1) {
            const at = (y * canvas.width + x) * 4;
            red += data[at] > 150 && data[at + 1] < 80 ? 1 : 0;
            dark += data[at] < 80 && data[at + 1] < 80 && data[at + 2] < 80 ? 1 : 0;
        }
        return { red, dark };
    }""")
    check('a watermark is drawn in the middle of the page and the words over it are seen', marked['red'] > 500 and marked['dark'] > 200 and read['left'] == ['faded-picture'], (marked, read))
    bring('colour-en')
    page.wait_for_timeout(300)
    check("the sheet's own colour fills it, under the words", near(colour(0, 0.02, 0.02), (0xDD, 0xEB, 0xF7)) and near(colour(0, 0.98, 0.98), (0xDD, 0xEB, 0xF7)))
    bring('background-en')
    page.wait_for_timeout(300)
    check("the sheet's own picture fills it", near(colour(0, 0.02, 0.98), (245, 237, 212)), colour(0, 0.02, 0.98))
    read = bring('sections-en')
    ends = page.evaluate("""() => {
        const view = window.editor;
        const starts = view.ask('sections').map((one) => one.id ?? null);
        const ends = view.ask('ends').map((end) => [end.where, end.first === true, end.even === true, end.section ? starts.indexOf(end.section) : 0, end.text]);
        return { ends, even: view.ask('sections')[0]['even-pages'] === true };
    }""")
    check("a Word file's sections and even pages come with their own heads and feet, each section showing the one before's where it has none",
          read['done'] is True and 'even-page-ends' not in read['left'] and ends['even'] is True
          and sorted(ends['ends']) == sorted([['head', False, False, 0, 'Head one'], ['head', False, True, 0, 'Head even'], ['foot', False, False, 0, 'Foot one'],
                                              ['head', False, False, 1, 'Head two'], ['head', True, False, 2, 'Cover three'], ['foot', True, False, 2, '']]), (read, ends))
    page.close()
    check('nothing went wrong while Word files came in', not faults, faults)

def review_checks(browser, url):
    """Words a view shows in place of others, chips at blocks' starts, a hidden caret, suggesting as a property, a picture kept in its shape in a field's box."""
    faults = []
    view = "document.querySelector('ed-editor').view"
    page = browser.new_page(viewport={'width': 1100, 'height': 800})
    page.on('console', lambda m: faults.append(m.text) if m.type == 'error' else None)
    page.on('pageerror', lambda e: faults.append(str(e)))
    page.goto(url.replace('index.html', 'element.html?menus'))
    page.wait_for_function("window.heard.includes('ready')")
    settle = "new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done)))"
    page.evaluate(f"{view}.focus()")
    page.keyboard.type('The price is high today')
    page.evaluate(f"(() => {{ const v = {view}; v.run('set-ref', {{ value: 'terms' }}); }})()")
    page.evaluate(settle)
    green = [0x1e, 0x7f, 0x4e]
    before = page.evaluate(COLOURED, [0, *green])
    text = page.evaluate(f"{view}.text()")
    shown = page.evaluate(f"""(() => {{
        const v = {view};
        document.querySelector('ed-editor').style.setProperty('--ed-stand-in-ink', 'rgb(30, 127, 78)');
        return v.standIn([{{ ref: 'terms', from: 13, to: 17, words: 'fair and low' }}, {{ ref: 'terms', from: 23, words: ' indeed', ink: 0xc92a2aff, struck: true }}]);
    }})()""")
    page.evaluate(settle)
    after = page.evaluate(COLOURED, [0, *green])
    red = page.evaluate(COLOURED, [0, 0xc9, 0x2a, 0x2a])
    check('a view shows words in place of others in the page\'s colour for them, and words put in struck through, and the document is not changed',
          shown == 2 and before['count'] == 0 and after['count'] > 15 and red['count'] > 8 and page.evaluate(f"{view}.text()") == text, (shown, before, after, red))
    # Click a highlighted part of an insertion, past both Arabic and a surrogate pair.
    page.evaluate(f"""() => {{
        const v = {view};
        window.pressedMarks = [];
        v.onMark = (group, mark) => window.pressedMarks.push([group, mark.noteId]);
        const words = 'عقد 📄 fair price ';
        const from = words.indexOf('fair');
        v.standIn([{{ref:'terms', from:13, words, marks:[{{from, to:from+4, color:0xfae260ff, group:'notes', noteId:'n1'}}]}}]);
    }}""")
    page.evaluate(settle)
    target = page.evaluate("""() => {
        const canvas = document.querySelector('.ed-page canvas');
        const box = canvas.getBoundingClientRect();
        const {width,height} = canvas;
        const data = canvas.getContext('2d').getImageData(0,0,width,height).data;
        let left=width, right=0, top=height, bottom=0;
        for(let i=0;i<data.length;i+=4) {
            if(data[i]!==250 || data[i+1]!==226 || data[i+2]!==96) continue;
            const x=(i/4)%width, y=Math.floor(i/4/width);
            left=Math.min(left,x);right=Math.max(right,x);top=Math.min(top,y);bottom=Math.max(bottom,y);
        }
        return right>left ? [box.left+(left+right)*box.width/(2*width),box.top+(top+bottom)*box.height/(2*height)] : null;
    }""")
    check('a note has its own highlight in the proposed words', target is not None, target)
    page.mouse.click(*target)
    check('a click on proposed words identifies the note without editing the contract',
          page.evaluate('window.pressedMarks') == [['notes', 'n1']] and page.evaluate(f"{view}.text()") == text, page.evaluate('window.pressedMarks'))
    page.evaluate(f"{view}.standIn([])")
    page.evaluate(settle)
    check('none asked for shows the text as it is', page.evaluate(COLOURED, [0, *green])['count'] == 0)
    # A chip at the block's start, outside its first line; a press tells the application the chip it gave.
    pencil = '<svg viewBox="0 0 16 16"><path d="M2 14l3-1 8-8-2-2-8 8z" fill="currentColor"/><script>window.bad = 1</script></svg>'
    count = page.evaluate(f"(icon) => {{ const v = {view}; window.chipped = []; v.onChip = (chip) => window.chipped.push(chip); return v.chips([{{ ref: 'terms', icon, label: 'Proposed wording', edit: 'e1' }}, {{ ref: 'nowhere', label: 'x' }}]); }}", pencil)
    page.evaluate(settle)
    placed = page.evaluate(f"""(() => {{
        const v = {view};
        const chip = document.querySelector('.ed-chip');
        const block = v.ask('blocks', {{ ref: 'terms' }})[0];
        const line = v.boxOf(block.frames[0]);
        const box = chip.getBoundingClientRect();
        return {{ box: [box.left, box.top, box.width, box.height], line: [line.left, line.top, line.width, line.height], label: chip.getAttribute('aria-label'), svg: !!chip.querySelector('svg'), script: !!chip.querySelector('script') }};
    }})()""")
    box, line = placed['box'], placed['line']
    page.mouse.click(box[0] + box[2] / 2, box[1] + box[3] / 2)
    told = page.evaluate("window.chipped")
    check('a chip stands outside where its block\'s first line starts, by its middle, with its icon and words; a press tells the chip given',
          count == 1 and box[0] + box[2] <= line[0] and line[0] - (box[0] + box[2]) < 20 and abs((box[1] + box[3] / 2) - (line[1] + line[3] / 2)) < 8
          and placed['label'] == 'Proposed wording' and placed['svg'] and not placed['script'] and told == [{'ref': 'terms', 'icon': pencil, 'label': 'Proposed wording', 'edit': 'e1'}],
          (count, placed, told))
    page.evaluate(f"{view}.setZoom(1.5)")
    page.evaluate(settle)
    zoomed = page.evaluate(f"(() => {{ const v = {view}; const line = v.boxOf(v.ask('blocks', {{ ref: 'terms' }})[0].frames[0]); const box = document.querySelector('.ed-chip').getBoundingClientRect(); return [box.right <= line.left, line.left - box.right]; }})()")
    page.evaluate(f"{view}.setZoom(1)")
    gone = page.evaluate(f"{view}.chips([]) === 0 && document.querySelectorAll('.ed-chip').length === 0")
    check('a chip keeps beside its block at another size, and none asked for leaves none', zoomed[0] and zoomed[1] < 30 and gone, zoomed)
    # The caret is hidden while the application's own box holds the user; what is picked offers no bar.
    caret = "(() => { const c = document.querySelector('.ed-front'); const d = c.getContext('2d').getImageData(0, 0, c.width, c.height).data; let n = 0; for (let i = 3; i < d.length; i += 4) n += d[i] > 0; return n; })()"
    page.evaluate(f"{view}.focus()")
    page.keyboard.press('End')
    page.evaluate(settle)
    seen = page.evaluate(caret)
    page.evaluate(f"{view}.caretHidden = true")
    page.evaluate(settle)
    hidden = page.evaluate(caret)
    page.keyboard.press('Shift+Home')
    page.wait_for_timeout(300)
    bars = page.evaluate("document.querySelectorAll('.ed-float:not(.ed-at-picture)').length")
    picked = page.evaluate(f"{view}.engine.picked_text()")
    page.evaluate(f"{view}.caretHidden = false")
    page.keyboard.press('End')
    page.evaluate(settle)
    back = page.evaluate(caret)
    check('a caret hidden by the application is not drawn and picked text offers no bar, and it is drawn again when given back',
          seen > 0 and hidden == 0 and bars == 0 and picked == 'The price is high today' and back > 0 and page.evaluate(f"{view}.caretHidden") is False, (seen, hidden, bars, picked, back))
    # Suggesting as a property: what is written is a suggestion while it is true.
    page.evaluate(f"{view}.suggest(false, 'Ann')")
    page.evaluate(f"{view}.suggesting = true")
    page.keyboard.type(' now')
    open_ = page.evaluate(f"({view}.ask('suggestions') ?? []).map((one) => [one.who, one.inserted])")
    page.evaluate(f"{view}.suggesting = false")
    page.keyboard.type('!')
    still = page.evaluate(f"[{view}.suggesting, ({view}.ask('suggestions') ?? []).length]")
    check('view.suggesting = true makes what is written a suggestion under the name given before, false stops it',
          open_ == [['Ann', ' now']] and still == [False, 1], (open_, still))
    # A picture in a field's box of another shape keeps its own, in the box's middle.
    page.evaluate(f"""(() => {{
        const v = {view};
        const canvas = Object.assign(document.createElement('canvas'), {{ width: 40, height: 10 }});
        const paint = canvas.getContext('2d');
        paint.fillStyle = '#ff0000'; paint.fillRect(0, 0, 40, 10);
        v.run('split-block');
        v.run('insert-field', {{ id: 'sig', name: 'Signature', type: 'signature', width: 100 * 64, height: 40 * 64 }});
        v.run('set-field', {{ id: 'sig', value: canvas.toDataURL('image/png') }});
    }})()""")
    page.wait_for_timeout(500)
    page.evaluate(settle)
    fit = page.evaluate(f"""(() => {{
        const v = {view};
        const field = v.ask('fields').find((one) => one.id === 'sig');
        const k = v.scale / 64;
        const spot = v.spot(field);
        const page = document.querySelector('.ed-page[data-page="0"]').getBoundingClientRect();
        const pages = v.pages.getBoundingClientRect();
        return {{ left: pages.left + spot.left - page.left, top: pages.top + spot.top - page.top, width: field.width * k, height: field.height * k }};
    }})()""")
    reds = page.evaluate("""([page, r, g, b]) => {
        const canvas = document.querySelector(`.ed-page[data-page="${page}"] canvas`);
        const { width, height } = canvas;
        const data = canvas.getContext('2d').getImageData(0, 0, width, height).data;
        let left = width, top = height, right = 0, bottom = 0, count = 0;
        for (let y = 0; y < height; y += 1) for (let x = 0; x < width; x += 1) {
            const at = (y * width + x) * 4;
            if (Math.abs(data[at] - r) < 4 && Math.abs(data[at + 1] - g) < 4 && Math.abs(data[at + 2] - b) < 4) {
                count += 1; left = Math.min(left, x); right = Math.max(right, x + 1); top = Math.min(top, y); bottom = Math.max(bottom, y + 1);
            }
        }
        const k = canvas.clientWidth / width;
        return { count, left: left * k, top: top * k, right: right * k, bottom: bottom * k };
    }""", [0, 255, 0, 0])
    centre = lambda one: ((one['left'] + one['right']) / 2, (one['top'] + one['bottom']) / 2)
    drawn = reds['right'] - reds['left'], reds['bottom'] - reds['top']
    check('a picture of another shape than its field\'s box keeps its shape, as wide as the box, in the box\'s middle',
          reds['count'] > 100 and abs(drawn[0] / max(drawn[1], 1) - 4) < 0.5 and abs(drawn[0] - fit['width']) < 3
          and abs(centre(reds)[0] - (fit['left'] + fit['width'] / 2)) < 3 and abs(centre(reds)[1] - (fit['top'] + fit['height'] / 2)) < 3 and not faults,
          (reds, fit, faults))
    page.close()


def app_checks(browser, url):
    """What an application does to the document itself: blocks by their ids, places to fill, a locked view written to, the document taken out."""
    faults = []
    element = "document.querySelector('ed-editor')"
    view = f"{element}.view"
    page = browser.new_page(viewport={'width': 1100, 'height': 700})
    page.on('console', lambda m: faults.append(m.text) if m.type == 'error' else None)
    page.on('pageerror', lambda e: faults.append(str(e)))
    page.goto(url.replace('index.html', 'element.html'))
    page.wait_for_function("window.heard.includes('ready')")
    page.evaluate(f"{view}.focus()")
    page.keyboard.type('Dear NAME, pay SUM by DATE.')
    page.keyboard.press('Enter')
    page.keyboard.type('Signed: WHO')
    blocks = page.evaluate(f"{view}.ask('blocks')")
    ids = [block.get('id') for block in blocks]
    one = page.evaluate(f"{view}.ask('blocks', {{ ref: {ids[1]!r} }}).map((block) => block.text)")
    check('every block of text tells an id of its own, which finds it again',
          len(ids) == 2 and all(isinstance(i, str) and len(i) == 36 for i in ids) and ids[0] != ids[1] and one == ['Signed: WHO'], (ids, one))
    # Places to fill: the Tab key goes from one to the next, and what is typed moves the later ones along.
    started = page.evaluate(f"{view}.stops([{{ ref: {ids[0]!r}, from: 5, to: 9 }}, {{ ref: {ids[0]!r}, from: 15, to: 18 }}, {{ ref: {ids[0]!r}, from: 22, to: 26 }}, {{ ref: {ids[1]!r}, from: 8, to: 11 }}])")
    page.keyboard.type('Saad Batwa')
    page.keyboard.press('Tab')
    page.keyboard.type('90')
    page.keyboard.press('Tab')
    page.keyboard.press('Tab')
    page.keyboard.type('me')
    page.keyboard.press('Shift+Tab')
    page.keyboard.type('Sunday')
    page.keyboard.press('Shift+Tab')
    page.keyboard.type('95')
    page.keyboard.press('Tab')
    page.keyboard.press('Tab')
    page.keyboard.press('Tab')
    over = page.evaluate(f"{view}.tour")
    texts = page.evaluate(f"{view}.ask('blocks').map((block) => block.text)")
    check('the Tab key leads through places to fill, each still in its place after the ones before it were typed over',
          started is True and texts == ['Dear Saad Batwa, pay 95 by Sunday.', 'Signed: me'] and over is None, (started, texts, over))
    # What is picked is told with where its ends stand, whichever way it was picked.
    told_picked = page.evaluate(f"""(() => {{
        const view = {view};
        const none = (view.run('pick-block', {{ ref: {ids[0]!r}, from: 3, to: 3 }}), view.pickedText());
        view.run('pick-block', {{ ref: {ids[0]!r}, from: 5, to: 9 }});
        const one = view.pickedText();
        view.run('pick-block', {{ ref: {ids[0]!r}, from: 5, through: {ids[1]!r} }});
        const two = view.pickedText();
        return [none, one, [two.from.id === {ids[0]!r}, two.from.offset, two.to.id === {ids[1]!r}, two.text.includes('Signed')]];
    }})()""")
    check('what is picked is told with its words and where its two ends stand',
          told_picked[0] is None and told_picked[1] == {'text': 'Saad', 'from': {'id': ids[0], 'offset': 5}, 'to': {'id': ids[0], 'offset': 9}} and told_picked[2] == [True, 5, True, True], told_picked)
    # A view set to be read only: the user changes nothing, the application still may, and need not scroll.
    page.evaluate(f"{view}.setEditable(false)")
    page.keyboard.type('zzz')
    refused = page.evaluate(f"{view}.run('write-block', {{ ref: {ids[1]!r}, text: 'no' }})")
    forced = page.evaluate(f"{view}.run('write-block', {{ ref: {ids[1]!r}, text: 'Signed: the buyer' }}, {{ force: true }})")
    typed = page.keyboard.type('zzz')
    locked = page.evaluate(f"{view}.ask('blocks').map((block) => block.text)")
    # And what it brings: not as the user, but as itself.
    brought_locked = page.evaluate(f"""(() => {{
        const view = {view};
        const as_user = view.bring('<p>not this</p>', {{ after: true }});
        const as_itself = view.forced(() => view.bring('<p>brought by the application</p>', {{ after: true }}));
        const texts = view.ask('blocks').map((block) => block.text);
        view.forced(() => view.undo());
        return [Boolean(as_user), Boolean(as_itself), texts.at(-1), view.ask('blocks').length];
    }})()""")
    page.evaluate(f"{view}.setEditable(true)")
    check('a view set to be read only takes what its application writes with force, and nothing else',
          not (refused or {}).get('changed') and (forced or {}).get('changed') is True and locked == ['Dear Saad Batwa, pay 95 by Sunday.', 'Signed: the buyer']
          and brought_locked == [False, True, 'brought by the application', 2], (refused, forced, locked, brought_locked))
    page.evaluate(f"(() => {{ for (let i = 0; i < 80; i += 1) {{ {view}.run('add-block', {{ text: 'line ' + i }}); }} }})()")
    page.wait_for_function(f"{view}.state.complete")
    page.evaluate(f"(() => {{ {view}.run('pick-block', {{ ref: {ids[0]!r}, from: 0 }}); }})()")
    top = page.evaluate(f"{view}.host.scrollTop")
    last = page.evaluate(f"{view}.ask('blocks').at(-1).id")
    page.evaluate(f"{view}.run('pick-block', {{ ref: {last!r} }}, {{ still: true }})")
    stayed = page.evaluate(f"{view}.host.scrollTop")
    page.evaluate(f"{view}.run('pick-block', {{ ref: {last!r} }})")
    followed = page.evaluate(f"{view}.host.scrollTop")
    check('a command run with still leaves the window where it is, where otherwise it follows the caret',
          stayed == top and followed > top + 200, (top, stayed, followed))
    # The document taken out of the page and shown again in another editor with no server.
    again = page.evaluate(f"""async () => {{
        const {{ mount }} = await import('./mount.js');
        const kept = {view}.snapshot();
        const host = document.createElement('div');
        host.style.cssText = 'height: 300px; overflow: auto';
        document.body.append(host);
        const other = await mount(host, {{ snapshot: kept }});
        const texts = other.view.ask('blocks').map((block) => block.text);
        other.view.destroy?.();
        host.remove();
        return [kept.length, texts.slice(0, 2), texts.length];
    }}""")
    check('the document is taken out of the page as bytes and shown again from them',
          again[0] > 100 and again[1] == ['Dear Saad Batwa, pay 95 by Sunday.', 'Signed: the buyer'] and again[2] == 82, again)
    # The end of the layout is waited for; a place in a block is asked for; the families used are told.
    asked = page.evaluate(f"""async () => {{
        const view = {view};
        const complete = await view.whenComplete();
        const state = view.state.complete;
        const [start] = view.ask('blocks', {{ ref: {ids[0]!r} }});
        const [later] = view.ask('blocks', {{ ref: {ids[0]!r}, offset: 10 }});
        const [past] = view.ask('blocks', {{ ref: {ids[0]!r}, offset: 4000 }});
        view.run('pick-block', {{ ref: {ids[0]!r}, from: 0, to: 4 }}, {{ still: true }});
        view.run('set-font', {{ value: 'Amiri' }}, {{ still: true }});
        const fonts = view.ask('fonts');
        view.undo();
        return {{ complete, state, same: start.y === later.y && start.page === later.page, moved: later.x - start.x, further: past.x - later.x, fonts }};
    }}""")
    check('the end of the layout is waited for, a place inside a block is told, and the families the text says',
          asked['complete'] is True and asked['state'] is True and asked['same'] and asked['moved'] > 64 * 20 and asked['further'] > 64 * 20
          and asked['fonts'] == [{'family': 'Amiri', 'letters': 4}], asked)
    # A field its writer filled with many words stands on several lines: a press on any of them finds it.
    wrapped = page.evaluate(f"""async () => {{
        const view = {view};
        view.run('pick-block', {{ ref: {ids[0]!r}, from: 5 }}, {{ still: true }});
        view.run('insert-field', {{ id: 'terms', name: 'Terms', type: 'text' }}, {{ still: true }});
        view.run('set-field', {{ id: 'terms', value: 'the goods are delivered within thirty days of the order and paid for within sixty days of delivery, at the place the buyer names in writing before the goods are sent out' }}, {{ still: true }});
        await view.whenComplete();
        const field = view.ask('fields').find((one) => one.id === 'terms');
        const lines = (field.lines ?? '').split(';').filter(Boolean).map((line) => line.split(' ').map(Number));
        const last = lines.at(-1);
        const found = last ? view.fieldAt(field.page, last[0] + last[2] / 2, last[1] + last[3] / 2)?.id : null;
        const first = view.fieldAt(field.page, field.x + 64, field.y + 64)?.id;
        const beside = last ? view.fieldAt(field.page, last[0] + last[2] + 640, last[1] + last[3] / 2) : 'none';
        for (let n = 0; n < 2; n += 1) view.undo();
        return {{ flows: field.flows, lines: lines.length, found, first, beside }};
    }}""")
    check('a field whose words go on over lines is found by a press on any of its lines',
          wrapped['flows'] is True and wrapped['lines'] >= 1 and wrapped['found'] == 'terms' and wrapped['first'] == 'terms' and wrapped['beside'] is None, wrapped)
    # A look at the document as it would read with every suggestion taken, or left, nothing answered.
    looked = page.evaluate(f"""async () => {{
        const {{ mount }} = await import('./mount.js');
        const view = {view};
        view.suggest(true, 'Ann');
        view.run('pick-block', {{ ref: {ids[1]!r}, from: 0 }}, {{ still: true }});
        view.run('insert-text', {{ text: 'SUGGESTED ' }}, {{ still: true }});
        const read = async (bytes) => {{
            const host = document.createElement('div');
            host.style.cssText = 'height: 200px; overflow: auto';
            document.body.append(host);
            const other = await mount(host, {{ snapshot: bytes, seat: 'reader' }});
            const text = other.view.ask('blocks')[1].text;
            const open = other.view.ask('suggestions').length;
            other.view.destroy?.();
            host.remove();
            return [text, open];
        }};
        const taken = await read(view.asIfAnswered(true));
        const left = await read(view.asIfAnswered(false));
        const open = view.ask('suggestions').length;
        view.run('reject-suggestion', {{}}, {{ still: true }});
        view.suggest(false);
        return {{ taken, left, open, after: view.ask('blocks')[1].text }};
    }}""")
    check('the document is looked at as it would read with every suggestion taken, or left, and nothing is answered by looking',
          looked['taken'] == ['SUGGESTED Signed: the buyer', 0] and looked['left'] == ['Signed: the buyer', 0] and looked['open'] == 1 and looked['after'] == 'Signed: the buyer', looked)
    # A press on text the application marked is told; where the caret stands is told; words with a separator.
    marked = page.evaluate(f"""async () => {{
        const view = {view};
        await view.whenComplete();
        view.host.scrollTop = 0;
        const heard = [];
        view.onMark = (group, stretch) => heard.push([group, stretch.note, stretch.from]);
        view.mark('notes', [{{ ref: {ids[0]!r}, from: 5, to: 15, note: 'n1' }}, {{ ref: {ids[1]!r}, from: 0, to: 6, note: 'n2' }}]);
        view.mark('search', [{{ ref: {ids[0]!r}, from: 0, to: 30 }}]);
        const press = (offset) => {{
            const [at] = view.ask('blocks', {{ ref: {ids[0]!r}, offset }});
            view.click(at.page, at.x + 16, at.y + at.height / 2, false);
            return view.where();
        }};
        const inside = press(8);
        const outside = press(24);
        // A mark stays on its text: after words are typed before it, a press where it was is
        // told nothing and a press where it is now is told it.
        const first = view.onMark;
        const later = [];
        view.onMark = (group, stretch) => later.push(`${{group}}:${{stretch.note ?? ''}}`);
        view.run('pick-block', {{ ref: {ids[0]!r}, from: 0, to: 0 }});
        view.run('insert-text', {{ text: 'XXXXXXXXXXXX' }});
        await view.whenComplete();
        press(8);
        const was = later.splice(0);
        press(20);
        const now = later.splice(0).sort();
        view.undo();
        await view.whenComplete();
        view.onMark = first;
        view.mark('notes');
        const after = press(8);
        view.mark('search');
        view.onMark = () => {{}};
        const words = view.text({{ between: ' | ' }});
        return {{ inside, outside, was, now, after: after.offset, heard, same: words.split(' | ').length === view.text().split('\\n').length && !words.includes('\\n') }};
    }}""")
    check('a press on text the application marked is told with the mark, the caret says where it stands, and the words are had with a separator',
          marked['inside']['id'] == ids[0] and 7 <= marked['inside']['offset'] <= 9 and marked['outside']['offset'] >= 23
          and marked['heard'] == [['search', None, 0], ['notes', 'n1', 5], ['search', None, 0], ['search', None, 0]] and marked['same'] is True
          and marked['was'] == [] and marked['now'] == ['notes:n1', 'search:'], marked)
    # Content the application adds after a block it names: blocks of their own, the caret where it was.
    added = page.evaluate(f"""(() => {{
        const view = {view};
        const before = JSON.stringify(view.where());
        const count = view.ask('blocks').length;
        const done = view.bring('<h2>Terms</h2><ul><li>first</li><li>second</li></ul>', {{ after: {ids[0]!r}, ref: 'terms' }});
        const blocks = view.ask('blocks');
        const at = blocks.findIndex((block) => block.ref === 'terms');
        const told = {{ done, more: blocks.length - count, at, texts: blocks.slice(at, at + 3).map((block) => block.text), kind: blocks[at]?.kind,
            same: JSON.stringify(view.where()) === before, none: view.bring('<p>x</p>', {{ after: 'nobody' }}) }};
        view.undo();
        return {{ ...told, back: view.ask('blocks').length - count }};
    }})()""")
    check('content an application adds after a block it names is blocks of their own, with the caret where it was and one step to take back',
          added == {'done': True, 'more': 3, 'at': 1, 'texts': ['Terms', 'first', 'second'], 'kind': 'heading', 'same': True, 'none': False, 'back': 0}, added)
    # A block is read with its looks and put back whole: what an assistant's change keeps to undo by.
    rewritten = page.evaluate(f"""(() => {{
        const view = {view};
        const before = JSON.stringify(view.where());
        view.run('pick-block', {{ ref: {ids[1]!r}, from: 0, to: 6 }});
        view.run('toggle-bold');
        const kept = view.htmlOf({ids[1]!r});
        const text = () => view.ask('blocks', {{ ref: {ids[1]!r} }})[0]?.text;
        const was = text();
        const count = view.ask('blocks').length;
        const done = view.replaceWith('<p>Rewritten by <i>the assistant</i></p>', {ids[1]!r});
        const now = text();
        const back = view.replaceWith(kept, {ids[1]!r});
        const again = [text(), view.htmlOf({ids[1]!r}) === kept, view.ask('blocks').length === count];
        const two = view.htmlOf({ids[0]!r}, {ids[1]!r});
        view.undo(); view.undo(); view.undo();
        return {{ bold: /<b>/.test(kept), was, done, now, back, again, two: (two.match(/<p/g) ?? []).length, none: [view.htmlOf('nobody'), view.replaceWith('<p>x</p>', 'nobody')], same: JSON.stringify(view.where()) !== undefined && before !== undefined }};
    }})()""")
    check('a block is read with its looks, rewritten whole and put back as it was, each one step',
          rewritten['bold'] and rewritten['done'] and rewritten['now'] == 'Rewritten by the assistant' and rewritten['back']
          and rewritten['again'] == [rewritten['was'], True, True] and rewritten['two'] == 2 and rewritten['none'] == [None, False], rewritten)
    # A paragraph written out and put in again keeps the room around it and the height of its lines.
    spaced = page.evaluate(f"""(() => {{
        const view = {view};
        view.run('pick-block', {{ ref: {ids[1]!r}, from: 0, to: 0 }});
        view.run('set-spacing', {{ 'space-before': 1280, 'space-after': 640 }});
        view.run('set-line-height', {{ percent: 150 }});
        view.run('set-text-size', {{ value: 1152 }});
        view.run('set-indent', {{ 'indent-start': 2304, 'first-line': 576 }});
        view.run('set-keep', {{ 'keep-next': true }});
        view.run('set-tabs', {{ value: '9216:s;18432:e:d' }});
        const html = view.htmlOf({ids[1]!r});
        view.bring(html, {{ after: true }});
        const last = view.ask('blocks').at(-1).id;
        view.run('pick-block', {{ ref: last, from: 0, to: 0 }});
        const attrs = view.look().attrs;
        for (let step = 0; step < 7; step += 1) view.undo();
        return [/data-ed-set="[^"]*space-before=1280;space-after=640;line-percent=150/.test(html), attrs['space-before'], attrs['space-after'], attrs['line-percent'],
            attrs['text-size'], attrs['indent-start'], attrs['first-line'], attrs['keep-next'], attrs['tabs'], /data-ed-set/.test(view.html())];
    }})()""")
    check('a paragraph put in again keeps the room around it, the height of its lines, the size of its text, its indents, what keeps it with the next and its tabs',
          spaced[:9] == [True, 1280, 640, 150, 1152, 2304, 576, True, '9216:s;18432:e:d'], spaced)
    # Pages the layout adds by itself after a change are told to who listens, to the last one.
    paged = page.evaluate(f"""async () => {{
        const view = {view};
        await view.whenComplete();
        const seen = [];
        const off = view.onChange((change) => seen.push([change.pages, change.complete]));
        view.bring(Array.from({{ length: 700 }}, (_, at) => `<p>line ${{at}}</p>`).join(''), {{ after: true }});
        await view.whenComplete();
        off();
        const pages = view.state.pages;
        // A change far above a window at the end of the document leaves the window where it is,
        // also while the pages below the change are made again.
        view.host.scrollTop = view.host.scrollHeight;
        const stood = view.host.scrollTop;
        view.bring('<p>one more above</p>', {{ after: {ids[0]!r} }});
        const during = view.host.scrollTop;
        await view.whenComplete();
        const kept = [stood > 1000, during >= stood - 2, view.host.scrollTop >= stood - 2];
        view.undo();
        view.undo();
        await view.whenComplete();
        view.host.scrollTop = 0;
        return {{ pages, last: seen.at(-1), told: seen.length, after: seen.length, kept }};
    }}""")
    check('pages the layout adds by itself after a change are told to who listens, to the last one',
          paged['pages'] > 5 and paged['last'] == [paged['pages'], True] and paged['told'] >= 2 and paged['kept'] == [True, True, True], paged)
    # A list whose numbers are closed by a bracket is copied as such and is such again when brought.
    closed = page.evaluate(f"""(() => {{
        const view = {view};
        const done = view.bring('<ol data-bracket="1"><li>one</li><li>two</li></ol><ol><li>plain</li></ol>', {{ after: true }});
        const html = view.html();
        view.undo();
        return [done, (html.match(/data-bracket="1"/g) ?? []).length, html.includes('<ol><li dir="ltr">plain')];
    }})()""")
    check('numbers closed by a bracket are copied so and brought so', closed == [True, 1, True], closed)
    # A comment tells where its words stand; a press on them is told; the application shows one stronger.
    commented = page.evaluate(f"""async () => {{
        const view = {view};
        await view.whenComplete();
        view.host.scrollTop = 0;
        view.run('pick-block', {{ ref: {ids[1]!r}, from: 0, to: 6 }});
        view.run('add-comment', {{ text: 'why', who: 'Ann' }});
        view.run('add-anchor', {{ thread: 'th', ref: {ids[1]!r}, from: 0, to: 6 }});
        const [comment] = view.ask('comments');
        const [anchor] = view.ask('anchors');
        const heard = [];
        view.onComment = (comments) => heard.push(comments.map((found) => found.text ?? found.thread));
        const press = (offset) => {{
            const [at] = view.ask('blocks', {{ ref: {ids[1]!r}, offset }});
            view.click(at.page, at.x + 16, at.y + at.height / 2, false);
        }};
        press(3);
        press(9);
        const shown = [view.showComment(comment.id), view.engine.marked_at('comment-shown').length, view.showComment(null), view.showComment('1.1'), view.showComment('th')];
        delete view.onComment;
        view.run('remove-comment', {{ id: comment.id }});
        view.run('remove-comment', {{ id: anchor.id }});
        return {{ range: [comment.block === {ids[1]!r}, comment.from, comment['to-block'] === {ids[1]!r}, comment.to], heard, shown, left: view.ask('comments').length }};
    }}""")
    check('a comment or an anchor tells where its words stand, a press on them is told, and the application shows one stronger',
          commented == {'range': [True, 0, True, 6], 'heard': [['th', 'why']], 'shown': [True, 0, False, False, True], 'left': 0}, commented)
    # A font file of many weights is read at the weights the application says: lighter letters are narrower.
    weighed = page.evaluate("""async () => {
        const { mount } = await import('./mount.js');
        const wide = async (font, bold) => {
            const host = document.createElement('div');
            host.style.cssText = 'height: 200px; overflow: auto';
            document.body.append(host);
            const other = await mount(host, { fonts: [{ family: 'Readex Pro', url: '../fixtures/fonts/ReadexPro-Variable.ttf', ...font }] });
            if (bold) other.view.run('toggle-bold');
            other.view.run('insert-text', { text: 'Whereas the Client wishes to subscribe' });
            const across = other.view.state.caret.x;
            other.view.destroy?.();
            host.remove();
            return across;
        };
        return { usual: await wide({}, false), light: await wide({ weight: 300 }, false), same: await wide({ weight: 400 }, false),
                 bold: await wide({}, true), lessBold: await wide({ boldWeight: 600 }, true), asUsual: await wide({ boldWeight: 400 }, true) };
    }""")
    check('a font file of many weights is read at the weights said: lighter letters are narrower, and bold is a weight of the same file',
          weighed['light'] < weighed['usual'] == weighed['same'] and weighed['bold'] > weighed['usual'] and weighed['usual'] < weighed['lessBold'] < weighed['bold']
          and weighed['asUsual'] == weighed['usual'], weighed)
    # Pictures that come in with pasted text from somewhere else are handed to the application to keep.
    pasted = page.evaluate(f"""async (base64) => {{
        const view = {view};
        const before = view.ask('images').length;
        const sent = [];
        view.upload = async (given) => {{ sent.push([given.name, given.type, given.size]); return `/fixtures/images/red.png?as=${{given.name}}`; }};
        const html = `<p>seal <img src="data:image/png;base64,${{base64}}" width="20" height="20"> and <img src="/fixtures/images/red.png" width="20" height="20"> here</p>`;
        const put = view.bring(html);
        const first = view.ask('images', {{ whole: true }}).slice(before).map((image) => image.src.slice(0, 22));
        await view.keeping;
        const then = view.ask('images', {{ whole: true }}).slice(before).map((image) => [image.src, image.width]);
        view.undo();
        const undone = view.ask('images').length - before;
        view.upload = null;
        return {{ put, first, then, sent, undone }};
    }}""", 'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8DwHwAFBQIAX8jx0gAAAABJRU5ErkJggg==')
    check('a picture pasted with text from somewhere else is kept by the application, one of its own is left, and one step takes the paste back',
          pasted['put'] is True and pasted['first'] == ['data:image/png;base64,', '/fixtures/images/red.p'] and pasted['then'] == [['/fixtures/images/red.png?as=pasted.png', 15 * 64], ['/fixtures/images/red.png', 15 * 64]]
          and len(pasted['sent']) == 1 and pasted['sent'][0][:2] == ['pasted.png', 'image/png'] and pasted['undone'] == 0, pasted)
    # An application that could not keep a picture's file — it fails, or answers nothing — gets no picture put in.
    unkept = page.evaluate(f"""async (base64) => {{
        const view = {view};
        const file = new File([Uint8Array.from(atob(base64), (c) => c.charCodeAt(0))], 'x.png', {{ type: 'image/png' }});
        const before = view.ask('images').length;
        view.upload = async () => {{ throw new Error('no room'); }};
        const failed = await view.insertPicture(file);
        view.upload = async () => '';
        const nothing = await view.insertPicture(file);
        view.upload = null;
        return [failed, nothing, view.ask('images').length - before];
    }}""", base64.b64encode(open(os.path.join(ROOT, 'fixtures/images/red.png'), 'rb').read()).decode())
    check('a picture the application could not keep is not put in', unkept == [False, False, 0], unkept)
    check('nothing went wrong in the page while the application worked on it', not faults, faults)
    page.close()


def field_hands(page, place_of, screen, scale):
    """A field under the mouse is framed, a press picks it whole, the mouse carries it along the text
    or off it, and any corner of its frame draws it larger. Everything made here is taken back."""
    page.keyboard.press('Control+End')
    page.evaluate("""(() => { const v = window.editor; v.run('split-block'); v.run('insert-text', { text: 'one two three four five six seven eight nine ten' });
        v.run('split-block'); v.run('insert-text', { text: 'before ' }); v.run('insert-field', { id: 'moved', name: 'Name', type: 'text', width: 60 * 64, height: 14 * 64 });
        v.run('insert-text', { text: ' after' }); })()""")
    page.wait_for_timeout(100)
    texts = lambda: page.evaluate("window.editor.ask('blocks').map((block) => block.text).slice(-2)")
    made = texts()
    was = place_of('moved')
    left, top, wide, tall = page.evaluate(screen, was)
    # Its box has round corners: the page shows at its very corner, its colour a little way in.
    corners = page.evaluate("""(field) => {
        const canvas = document.querySelector(`.ed-page[data-page="${field.page}"] canvas`);
        const k = window.editor.scale / 64 * window.editor.pageRatio(field.page);
        const at = (x, y) => [...canvas.getContext('2d').getImageData(Math.round(x * k), Math.round(y * k), 1, 1).data.slice(0, 3)];
        return [at(field.x + 16, field.y + 16), at(field.x + 6 * 64, field.y + field.height / 2)];
    }""", was)
    check('a field\'s box has round corners', corners[0] == [255, 255, 255] and corners[1] != [255, 255, 255], corners)
    # Dressed by this view alone, it is drawn in the colours given, and the document does not change.
    dressed = page.evaluate("""(field) => {
        const view = window.editor;
        const canvas = document.querySelector(`.ed-page[data-page="${field.page}"] canvas`);
        const k = view.scale / 64 * view.pageRatio(field.page);
        const at = () => [...canvas.getContext('2d').getImageData(Math.round((field.x + 6 * 64) * k), Math.round((field.y + field.height / 2) * k), 1, 1).data.slice(0, 3)];
        const steps = view.engine.steps();
        view.dress({ moved: { tint: 0xff0000ff, ink: 0x00ff00ff } });
        const red = at();
        view.dress();
        return [red, at(), view.engine.steps() === steps, view.ask('fields').find((one) => one.id === 'moved').tint ?? null];
    }""", was)
    check('a field dressed by one view alone is drawn in the colours given, and the document is as it was', dressed[0] == [255, 0, 0] and dressed[1] != [255, 0, 0] and dressed[2] is True and dressed[3] is None, dressed)
    page.evaluate("() => { window.overs = []; window.editor.onFieldOver = (field) => window.overs.push(field?.id ?? null); window.editor.fieldCursor = (field) => field.id === 'moved' ? 'help' : null; }")
    page.mouse.move(left + wide / 2, top + tall / 2)
    framed = page.evaluate("""(() => { const f = document.querySelector('.ed-field.ed-hover');
        return f && [f.dataset.field, f.querySelectorAll('i').length, getComputedStyle(document.querySelector('.ed-pages')).cursor]; })()""")
    deeper = page.evaluate("""(() => { const v = window.editor; const f = () => document.querySelector('.ed-field.ed-hover');
        const said = (tint) => { v.dress({ moved: { tint } }); v.placeFields(); return [f().style.background, f().style.mixBlendMode, getComputedStyle(f()).backgroundColor]; };
        const out = [said(0xfff3d6ff), said(0), said(0xfff3d600)]; v.dress(); v.placeFields(); return [...out, f().style.background]; })()""")
    check('under the mouse a field of a colour of its own is drawn deeper in that colour, a clear one as a usual field, never black',
          deeper[0][:2] == ['rgb(255, 249, 231)', 'multiply'] and deeper[1] == deeper[2] == ['', '', 'rgba(0, 0, 0, 0.05)'] and deeper[3] == '', deeper)
    page.evaluate("() => { window.clicked = []; window.editor.onField = (field) => window.clicked.push(field.id); }")
    page.mouse.down()
    page.mouse.up()
    picked = page.evaluate("[window.editor.fieldPicked()?.id ?? null, window.clicked]")
    check('a field in its line is framed under the mouse, with the pointer the application says, and a press picks it whole and tells the application',
          framed == ['moved', 4, 'help'] and picked == ['moved', ['moved']], (framed, picked))
    page.evaluate("window.editor.fieldCursor = () => null")
    page.evaluate("window.editor.holdField('moved')")
    page.mouse.move(left + wide / 2, top + tall + 120)
    kept = page.evaluate("[...document.querySelectorAll('.ed-field')].map((f) => [f.dataset.field, f.classList.contains('ed-hover')])")
    page.evaluate("window.editor.holdField(null)")
    gone = page.evaluate("document.querySelectorAll('.ed-field').length")
    overs = page.evaluate("window.overs")
    page.keyboard.press('ArrowLeft')
    repicked = page.evaluate("[window.editor.fieldPicked(), window.editor.pickField('moved'), window.editor.fieldPicked()?.id]")
    check('the application is told the field the mouse comes over and leaves, and may pick a field whole',
          overs == ['moved', None] and repicked == [None, True, 'moved'], (overs, repicked))
    check('a field the application holds open keeps its frame when the mouse leaves it, until it is let go', kept == [['moved', False]] and gone == 0, (kept, gone))
    # Carried among the words of the line above, it stands there and keeps its name: one step to take back.
    first = page.evaluate("(() => { const b = window.editor.ask('blocks').at(-2); return window.editor.boxOf({ ...b, width: 0, height: 0 }); })()")
    page.mouse.move(left + wide / 2, top + tall / 2)
    page.mouse.down()
    page.mouse.move(left + wide / 2, top - 10, steps=3)
    ghost = page.evaluate("document.querySelector('.ed-carried') !== null")
    page.mouse.move(first['left'] + 70, first['top'] + 6 * page.evaluate('window.editor.scale'), steps=4)
    line = page.evaluate("document.querySelector('.ed-drop-caret') !== null")
    page.mouse.up()
    along = texts()
    ids = page.evaluate("window.editor.ask('fields').map((field) => field.id)")
    page.evaluate("window.editor.undo()")
    back = texts()
    check('a field in its line is carried by the mouse into another line, keeping its name, one step to take back',
          ghost and line and '￼' in along[0] and along[1] == 'before  after' and 'moved' in ids and back == made, (ghost, line, made, along, ids, back))
    # Let go off the text, it floats with its box where it was let go; Escape on the way gives the move up.
    was = place_of('moved')
    left, top, wide, tall = page.evaluate(screen, was)
    page.mouse.move(left + wide / 2, top + tall / 2)
    page.mouse.down()
    page.mouse.move(left + wide / 2 + 40, top + tall / 2 + 120, steps=5)
    page.keyboard.press('Escape')
    page.mouse.up()
    stayed = [place_of('moved'), texts(), page.locator('.ed-carried, .ed-drop-caret').count()]
    page.mouse.move(left + wide / 2, top + tall / 2)
    page.mouse.down()
    page.mouse.move(left + wide / 2 + 40, top + tall / 2 + 120, steps=5)
    page.mouse.up()
    floated = place_of('moved')
    page.evaluate("window.editor.undo()")
    unfloated = [place_of('moved'), texts()]
    page.evaluate("window.editor.redo()")
    check('a field in its line let go off the text floats where it was let go, one step to take back, and Escape gives the move up',
          floated['floats'] is True and abs(floated['x'] - was['x'] - 40 * scale) < 64 and abs(floated['y'] - was['y'] - 120 * scale) < 64
          and stayed == [was, made, 0] and unfloated == [was, made] and place_of('moved') == floated, (was, stayed, floated, unfloated))
    # Drawn by its upper corner at the start, the box grows that way and its other corner stays.
    left, top, wide, tall = page.evaluate(screen, floated)
    page.mouse.move(left + wide / 2, top + tall / 2)
    page.mouse.move(left + 1, top + 1, steps=2)
    cursor = page.evaluate("getComputedStyle(document.elementFromPoint(%f, %f)).cursor" % (left + 1, top + 1))
    page.mouse.down()
    page.mouse.move(left - 19, top - 9, steps=4)
    page.mouse.up()
    grown = place_of('moved')
    check('a field is drawn larger by the corner across from its usual one, that corner moving and the other staying',
          cursor == 'nwse-resize' and abs(grown['width'] - floated['width'] - 20 * scale) < 64 and abs(grown['height'] - floated['height'] - 10 * scale) < 64
          and abs(grown['x'] + grown['width'] - floated['x'] - floated['width']) < 64 and abs(grown['y'] + grown['height'] - floated['y'] - floated['height']) < 64,
          (cursor, floated, grown))
    # Carried back onto the words of a line, a field that floats goes into the line, keeping its name and size: one step to take back.
    left, top, wide, tall = page.evaluate(screen, grown)
    first = page.evaluate("(() => { const b = window.editor.ask('blocks').at(-2); return window.editor.boxOf({ ...b, width: 0, height: 0 }); })()")
    page.mouse.move(left + wide / 2, top + tall / 2)
    page.mouse.down()
    page.mouse.move(left + wide / 2 + 5, top + tall / 2 + 5, steps=2)
    copied = page.evaluate("(() => { const c = document.querySelector('.ed-carried canvas'); return c ? [c.width > 0, [...c.getContext('2d').getImageData(0, 0, c.width, c.height).data].some((v, i) => i % 4 < 3 && v < 250)] : null; })()")
    page.mouse.move(first['left'] + 70, first['top'] + 6 * page.evaluate('window.editor.scale'), steps=4)
    chip = page.evaluate("document.querySelector('.ed-drop-caret') !== null && document.querySelector('.ed-drop-chip') !== null")
    page.mouse.up()
    inline = place_of('moved')
    lined = texts()
    page.evaluate("window.editor.undo()")
    unlined = place_of('moved')
    check('a field that floats carried onto the words of a line goes into it, its copy following the mouse and an outline beside the caret, keeping its name and size, one step to take back',
          copied == [True, True] and chip and inline['floats'] is False and '￼' in lined[0] and inline['width'] == grown['width'] and inline['said-height'] == grown['said-height']
          and unlined['floats'] is True and abs(unlined['x'] - grown['x']) < 64 and abs(unlined['y'] - grown['y']) < 64,
          (copied, chip, inline, lined, unlined, grown))
    # What an application adds to the step taken last is taken back with it.
    amended = page.evaluate("""(() => { const v = window.editor; const had = v.ask('blocks').at(-1).text;
        v.run('insert-text', { text: 'x' }); v.amend(() => v.run('insert-text', { text: 'y' })); const both = v.ask('blocks').at(-1).text;
        v.undo(); return [had, both, v.ask('blocks').at(-1).text]; })()""")
    check('what is amended to the last step is taken back with it', 'xy' in amended[1] and amended[1].replace('xy', '') == amended[0] and amended[2] == amended[0], amended)
    # Dragged from the application's list with `float: 'auto'`: on a line's words it stands in the line, off them it floats.
    dropped = page.evaluate("""async () => {
        const { DRAGGED } = await import('./editor.js');
        const view = window.editor;
        const pages = view.pages.getBoundingClientRect();
        const block = view.ask('blocks').at(-2);
        const short = view.ask('blocks').at(-1);
        const drop = (x, y, type = 'signature', on = block) => {
            const carried = new DataTransfer();
            carried.setData(DRAGGED, JSON.stringify({ name: 'insert-field', args: { name: 'Auto', type }, float: 'auto' }));
            const spot = view.spot({ page: on.page, x, y });
            const at = { clientX: pages.left + spot.left, clientY: pages.top + spot.top, bubbles: true, cancelable: true, dataTransfer: carried };
            view.pages.dispatchEvent(new DragEvent('dragover', at));
            view.pages.dispatchEvent(new DragEvent('drop', at));
            const made = view.ask('fields').find((field) => field.name === 'Auto');
            view.undo();
            return made?.floats ?? null;
        };
        const beyond = [short.x + 300 * 64, short.y + 6 * 64];
        return [drop(block.x + 30 * 64, block.y + 6 * 64), drop(block.x + 30 * 64, block.y + 200 * 64),
            drop(...beyond, 'text', short), drop(...beyond, 'signature', short), drop(short.x + 30 * 64, short.y + 200 * 64, 'text', short)];
    }""")
    check('a field dragged in to stand on words stands in their line, and floats off them; one of words stands in the line anywhere in its block, as the old page put it',
          dropped == [False, True, False, True, True], dropped)
    page.evaluate("() => { window.editor.onField = () => {}; for (let n = 0; n < 8; n += 1) window.editor.undo(); }")
    page.wait_for_timeout(100)
    check('and all of it is taken back', 'moved' not in page.evaluate("window.editor.ask('fields').map((field) => field.id)"), texts())


def main():
    server = serve()
    url = f'http://127.0.0.1:{server.server_address[1]}/shell/index.html'
    with sync_playwright() as p:
        found = sorted(glob.glob(os.path.expanduser('~/.cache/ms-playwright/chromium-*/chrome-linux*/chrome')))
        chrome = os.environ.get('ED_CHROME') or (found[-1] if found else None)
        # Asked for `webkit` — as the first word after the script, or in `ED_BROWSER` — what can be
        # run there is run on the engine Safari is built on.
        asked = os.environ.get('ED_BROWSER') or (sys.argv[1:] + ['chromium'])[0]
        chromium = asked == 'chromium'
        browser = p.chromium.launch(executable_path=chrome) if chromium else p.firefox.launch() if asked == 'firefox' else p.webkit.launch()
        page = browser.new_page(viewport={'width': 1100, 'height': 900}, device_scale_factor=2)
        page.add_init_script(CLIPBOARD)
        errors = []
        page.on('console', lambda m: errors.append(m.text) if m.type == 'error' else None)
        page.on('pageerror', lambda e: errors.append(str(e)))
        page.goto(url)
        page.wait_for_function('window.editor !== undefined')
        ink = lambda n=0: page.evaluate(INK, n)
        picked = lambda: page.evaluate('window.editor.engine.picked_text()')
        state = lambda: page.evaluate('({...window.editor.state})')
        pt = 96 / 72

        check('an empty page has no ink', ink()['count'] == 0, ink())
        check('the caret is drawn over the page', page.evaluate(
            "(() => { const c = document.querySelector('.ed-front'); const d = c.getContext('2d')"
            ".getImageData(0, 0, c.width, c.height).data; let n = 0;"
            " for (let i = 3; i < d.length; i += 4) n += d[i] > 0; return n; })()") > 0)

        page.keyboard.type('Hello world')
        first = ink()
        check('typed letters are drawn', first['count'] > 500, first)
        check('they start an inch from the left', abs(first['left'] - 72 * pt) < 3, first)
        check('and an inch from the top', 72 * pt < first['top'] + 1 < 90 * pt, first)

        page.keyboard.press('Enter')
        page.evaluate("window.editor.run('set-direction', { value: 'rtl' })")
        page.keyboard.insert_text('عقد تقديم خدمات')
        second = ink()
        check('an Arabic paragraph reaches the right margin', abs(second['right'] - (595 - 72) * pt) < 3, second)
        page.keyboard.press('Control+a')
        check('everything is picked', picked() == 'Hello world\nعقد تقديم خدمات', picked())
        check('picked text has a colour behind it', ink()['blue'] > 1000, ink())
        if SHOTS:
            page.screenshot(path=f'{SHOTS}/picked.png')

        # A click in the first line, then a click with shift further right: the letters between are picked.
        box = page.locator('.ed-page[data-page="0"]').bounding_box()
        line = box['y'] + first['top'] + 6
        page.mouse.click(box['x'] + first['left'] + 1, line)
        check('a click lets go of what was picked', picked() == '', picked())
        page.keyboard.down('Shift')
        page.mouse.click(box['x'] + first['right'] + 20, line)
        page.keyboard.up('Shift')
        check('a click with shift picks up to there', picked() == 'Hello world', picked())
        # A press on picked text would take hold of it: the caret goes elsewhere first.
        page.mouse.click(box['x'] + first['right'] + 20, line)
        page.mouse.move(box['x'] + first['left'] + 1, line)
        page.mouse.down()
        page.mouse.move(box['x'] + first['left'] + 40, line, steps=4)
        page.mouse.up()
        check('dragging picks', picked().startswith('Hel') and len(picked()) < 11, picked())

        page.mouse.dblclick(box['x'] + first['right'] - 10, line)
        check('a second click picks the word', picked() == 'world', picked())
        page.wait_for_timeout(600)
        page.mouse.click(box['x'] + first['right'] - 10, line, click_count=3)
        check('a third click picks the block', picked() == 'Hello world', picked())
        page.wait_for_timeout(600)
        page.mouse.click(box['x'] + first['right'] - 10, line)
        check('a click after a while is a first click again', picked() == '', picked())

        page.keyboard.press('Home')
        page.keyboard.press('Shift+Control+ArrowRight')
        check('a word is picked by keys', picked().strip() == 'Hello', picked())
        before = ink()
        page.click('button[data-int="1152"]')
        bigger = ink()
        check('a larger size is drawn larger', bigger['bottom'] > before['bottom'] + 5, (before, bigger))
        page.keyboard.press('Control+z')
        check('undo takes it back', abs(ink()['bottom'] - before['bottom']) < 1, ink())
        page.keyboard.press('Control+y')
        check('redo brings it again', abs(ink()['bottom'] - bigger['bottom']) < 1, ink())

        # Copy and paste through the browser's own clipboard events.
        page.keyboard.press('End')
        page.keyboard.press('Shift+Home')
        copied = page.evaluate("""() => {
            const data = new DataTransfer();
            const input = document.querySelector('.ed-input');
            input.dispatchEvent(new ClipboardEvent('copy', { clipboardData: data, cancelable: true }));
            return data.getData('text/plain');
        }""")
        check('copying hands the picked text over', copied == 'Hello world', copied)
        lines = '\n'.join(f'سطر رقم {n} في عقد طويل line {n}' for n in range(120))
        page.keyboard.press('Control+End')
        page.evaluate("""(text) => {
            const data = new DataTransfer();
            data.setData('text/plain', text);
            const input = document.querySelector('.ed-input');
            input.dispatchEvent(new ClipboardEvent('paste', { clipboardData: data, cancelable: true }));
        }""", lines)
        page.wait_for_function('window.editor.state.complete')
        pages = state()['pages']
        check('a long paste makes more pages', pages >= 3, pages)
        check('the caret is on the last page', state()['caret']['page'] == pages - 1, state())
        shown = page.evaluate("[...document.querySelectorAll('.ed-page')].map((e) => Number(e.dataset.page))")
        check('only the pages in the window are kept', len(shown) <= 3 and pages - 1 in shown, shown)
        check('the window followed the caret', page.evaluate("document.getElementById('host').scrollTop") > 1000)
        check('the last page has ink', ink(pages - 1)['count'] > 500)
        if SHOTS:
            page.screenshot(path=f'{SHOTS}/last.png')
        page.keyboard.press('Control+Home')
        page.wait_for_function("document.getElementById('host').scrollTop < 200")
        check('back at the top the first page is shown', ink(0)['count'] > 500)
        check('the page count is shown', str(pages) in page.inner_text('#status'), page.inner_text('#status'))
        if SHOTS:
            page.screenshot(path=f'{SHOTS}/top.png')
        # A look chosen with nothing picked lights its button and shows in the next letter typed.
        lit = lambda: page.evaluate("document.querySelector('button[data-run=\"toggle-bold\"]').classList.contains('on')")
        check('no button is lit over plain text', not lit())
        arabic_bold = """() => document.querySelector('.ed-input').dispatchEvent(new KeyboardEvent('keydown',
            {key: 'لا', code: 'KeyB', ctrlKey: true, bubbles: true, cancelable: true}))"""
        check('Ctrl+B toggles bold with the Arabic layout', not page.evaluate(arabic_bold) and lit())
        check('Ctrl+B turns bold off again', not page.evaluate(arabic_bold) and not lit())
        was = [state()['caret'], page.evaluate('window.editor.host.scrollTop')]
        page.keyboard.press('PageDown')
        now = [state()['caret'], page.evaluate('window.editor.host.scrollTop')]
        further = (now[0]['page'], now[0]['y']) > (was[0]['page'], was[0]['y'])
        check('the page key goes a window further on, and the pages with it', further and now[1] > was[1], (was, now))
        page.keyboard.press('PageUp')
        back = [state()['caret'], page.evaluate('window.editor.host.scrollTop')]
        check('and the other page key goes back', back[0]['page'] == was[0]['page'] and abs(back[0]['y'] - was[0]['y']) < 2000 and back[1] == was[1], (was, back))
        page.click('button[data-run="toggle-bold"]')
        check('the button of a chosen look is lit', lit())
        page.keyboard.type('Z')
        page.keyboard.press('Shift+ArrowLeft')
        look = page.evaluate('window.editor.look()')
        check('the letter typed has the look', picked() == 'Z' and look['props'].get('bold') is True, look)
        check('there is something to undo', look['canUndo'] and not page.is_disabled('#undo'), look)
        page.keyboard.press('ArrowRight')
        page.keyboard.press('ArrowRight')
        check('the button goes dark over plain text again', not lit())
        # A title: the first block set as one is drawn taller, and its button is lit.
        page.keyboard.press('Control+Home')
        plain = ink(0)
        page.click('button[data-level="1"]')
        title = ink(0)
        # The first block of the document, it stands under the room a title asks for above it.
        check('a title pushes the text below it down', title['bottom'] > plain['bottom'] + 10 or title['top'] > plain['top'] + 10, (plain, title))
        check('the button of the title is lit', page.evaluate(
            "document.querySelector('button[data-level=\"1\"]').classList.contains('on')"))
        check('the look says it is a title', page.evaluate('window.editor.look().kind') == 'heading')
        # A numbered list: the label is drawn left of where the text starts, and Tab moves an item in.
        page.keyboard.press('Control+End')
        page.keyboard.press('Enter')
        page.evaluate("window.editor.run('set-direction', { value: 'ltr' })")
        page.click('button[data-kind="decimal"]')
        page.keyboard.type('first item')
        page.keyboard.press('Enter')
        page.keyboard.type('second item')
        last = state()['pages'] - 1
        look = page.evaluate('window.editor.look()')
        check('the block is an item of a numbered list', look['attrs'].get('list') == 'decimal', look)
        check('its button is lit', page.evaluate(
            "document.querySelector('button[data-kind=\"decimal\"]').classList.contains('on')"))
        before = state()['caret']['x']
        page.keyboard.press('Tab')
        deeper = page.evaluate('window.editor.look()')
        check('the tab key moves the item a level in', deeper['attrs'].get('list-level') == 1, deeper)
        check('and its text with it', state()['caret']['x'] == before + 24 * 64, (before, state()))
        page.keyboard.press('Shift+Tab')
        check('with shift it comes back', 'list-level' not in page.evaluate('window.editor.look()')['attrs'])
        page.keyboard.press('Enter')
        page.keyboard.press('Enter')
        check('a new block asked for in an empty item ends the list',
              'list' not in page.evaluate('window.editor.look()')['attrs'])
        # Outside a list the key pushes the block in at its start, and writes a tab inside a line.
        page.keyboard.press('Tab')
        pushed = page.evaluate("window.editor.look().attrs['indent-start']")
        page.keyboard.press('Shift+Tab')
        back = page.evaluate("window.editor.look().attrs['indent-start'] ?? null")
        check('outside a list the tab key pushes a block in at its start, and with shift out', pushed == 24 * 64 and back is None, (pushed, back))
        page.keyboard.type('t')
        page.keyboard.press('Tab')
        page.keyboard.press('Shift+ArrowLeft')
        check('inside a line the tab key writes a tab', picked() == '\t', picked())
        if SHOTS:
            page.screenshot(path=f'{SHOTS}/list.png')
        # A table: its lines are drawn and the tab key goes through its cells.
        page.keyboard.press('Control+End')
        page.click('button[data-rows="3"]')
        page.keyboard.type('one')
        page.keyboard.press('Tab')
        page.keyboard.type('two')
        page.keyboard.press('Tab')
        page.keyboard.press('Tab')
        page.keyboard.type('four')
        page.keyboard.press('Shift+Tab')
        page.keyboard.press('Shift+Tab')
        page.keyboard.press('Shift+End')
        check('the tab key goes from cell to cell and back', picked() == 'two', picked())
        # Two cells of a row made one: the tab key then passes over the cell that is no longer shown.
        page.keyboard.press('Home')
        page.keyboard.press('Shift+End')
        page.keyboard.press('Shift+ArrowRight')
        page.click('button[data-run="merge-cells"]')
        page.keyboard.press('Tab')
        page.keyboard.press('Shift+End')
        check('cells of a row are merged into one', picked() == 'four', picked())
        page.keyboard.press('Shift+Tab')
        page.click('button[data-run="set-column-width"][data-width]')
        ruled = page.evaluate(RULED, state()['pages'] - 1)
        check('the lines of the table are drawn across the text area', ruled > 0.7, ruled)
        page.click('button[data-run="set-cell-fill"][data-int]')
        green = page.evaluate(COLOURED, [state()['pages'] - 1, 0xE2, 0xF0, 0xDA])
        check('a cell has a colour behind it', green['count'] > 500, green)
        page.click('button[data-run="set-table-lines"][data-value="none"]')
        bare = page.evaluate(RULED, state()['pages'] - 1)
        check('a table can be drawn without its lines', bare < 0.3, bare)
        page.click('button[data-run="set-table-lines"]:not([data-value])')
        if SHOTS:
            page.screenshot(path=f'{SHOTS}/table.png')
        # A picture in a line: fetched by the shell, drawn where the engine says.
        page.keyboard.press('Control+End')
        page.keyboard.press('Enter')
        page.evaluate("window.editor.run('insert-image', { src: '/fixtures/images/red.png', width: 120 * 64, height: 60 * 64 })")
        page.wait_for_function("window.editor.images.get('/fixtures/images/red.png')?.ready === true")
        red = page.evaluate(REDS, state()['pages'] - 1)
        check('the picture is drawn at its size', abs(red['width'] - 120 * pt) < 3 and abs(red['height'] - 60 * pt) < 3, red)
        page.keyboard.press('Shift+ArrowLeft')
        check('it is one character of the text', picked() == '￼', picked())
        # A picture written into the document itself is drawn too: a red dot, forty points square.
        page.keyboard.press('ArrowRight')
        page.keyboard.press('Enter')
        dot = 'data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8DwHwAFBQIAX8jx0gAAAABJRU5ErkJggg=='
        page.evaluate("(src) => window.editor.run('insert-image', { src, width: 40 * 64, height: 40 * 64 })", dot)
        page.wait_for_function("(src) => window.editor.images.get(src)?.ready === true", arg=dot)
        page.wait_for_timeout(100)
        inside = page.evaluate(REDS, state()['pages'] - 1)
        check('a picture kept in the document is drawn', inside['height'] > 60 * pt, inside)
        page.keyboard.press('Backspace')
        page.keyboard.press('Backspace')
        # A field: a box in the line that waits to be filled, then shows what it was filled with.
        page.keyboard.press('ArrowRight')
        page.keyboard.press('Enter')
        page.evaluate("window.editor.run('insert-field', { id: 'party', name: 'اسم الطرف', type: 'text', width: 150 * 64, height: 30 * 64 })")
        last = state()['pages'] - 1
        waits = page.evaluate(COLOURED, [last, 0xFF, 0xF1, 0xC2])
        check('an empty field is a box of its width, and of one line of words as tall as its line', abs(waits['width'] - 150 * pt) < 3 and 12 * pt < waits['height'] < 30 * pt, waits)
        check('its name is written in it', waits['count'] < 150 * pt * 30 * pt * page.evaluate('devicePixelRatio ** 2') * 0.97, waits)
        page.keyboard.press('Shift+ArrowLeft')
        seen = page.evaluate('window.editor.look()')['props']
        check('a field that is picked says what it is', seen.get('field') == 'party' and seen.get('field-type') == 'text', seen)
        page.keyboard.press('ArrowRight')
        page.evaluate("window.editor.run('set-field', { id: 'party', value: 'شركة المثال' })")
        filled = page.evaluate(COLOURED, [last, 0xE4, 0xEC, 0xF7])
        left = page.evaluate(COLOURED, [last, 0xFF, 0xF1, 0xC2])
        check('filled by its name, it changes colour', filled['count'] > 1000 and left['count'] == 0, (filled, left))
        # A field that floats: over the page, taking no room in its line.
        before = state()['caret']
        page.evaluate("window.editor.run('insert-field', { id: 'float', name: 'توقيع', type: 'signature', width: 100 * 64, height: 40 * 64, x: 250 * 64, y: 0 })")
        after = state()['caret']
        check('a field that floats takes no room in its line', after['x'] == before['x'] and after['y'] == before['y'], (before, after))
        floats = page.evaluate(COLOURED, [last, 0xFF, 0xD8, 0xA8])
        check('and is drawn over the page', abs(floats['width'] - 100 * pt) < 3 and abs(floats['height'] - 40 * pt) < 3, floats)
        told = page.evaluate("window.editor.ask('fields')")
        party = {'id': 'party', 'name': 'اسم الطرف', 'type': 'text', 'value': 'شركة المثال', 'required': False, 'filled': True, 'floats': False}
        check('the application is told the fields', len(told) == 2 and party.items() <= told[0].items() and told[1]['floats'] is True, told)
        stands = [told[0].get(side) for side in ('page', 'width', 'height')]
        # A field its writer filled stands in its line as words: as wide as they are, as tall as the line.
        check('and where each stands on its page', stands[0] == last and 0 < stands[1] < 150 * 64 and 0 < stands[2] < 30 * 64 and told[0].get('flows') is True and told[1].get('width') == 100 * 64 and told[0]['y'] > 0, told)
        waited = page.evaluate("[window.editor.ask('fields', { waiting: true }).map((field) => field.id), window.editor.ask('weather')]")
        check('and which of them the document waits for', waited == [['float'], None], waited)
        # A click on a field's box tells the application which field it is; a click beside it does not.
        page.evaluate("() => { window.clicked = []; window.editor.onField = (field) => window.clicked.push(field.id); }")
        spots = page.evaluate("""() => window.editor.ask('fields').map((field) => {
            const k = window.editor.scale / 64;
            const box = document.querySelector(`.ed-page[data-page="${field.page}"]`).getBoundingClientRect();
            return [box.left + (field.x + field.width / 2) * k, box.top + (field.y + field.height / 2) * k, box.left + (field.x + field.width) * k + 40, box.top + (field.y + field.height) * k + 40];
        })""")
        page.mouse.click(spots[0][0], spots[0][1])
        page.mouse.click(spots[1][0], spots[1][1])
        hit = page.evaluate('window.clicked')
        page.mouse.click(spots[1][2], spots[1][3])
        check('a click on a field tells the application which', hit == ['party', 'float'] and page.evaluate('window.clicked') == hit, (hit, page.evaluate('window.clicked')))
        page.evaluate("() => { window.editor.onField = () => {}; }")
        # A field that floats is moved by the mouse, and any field made larger by its corner.
        place_of = lambda name: page.evaluate("(name) => window.editor.ask('fields').find((field) => field.id === name)", name)
        screen = """(field) => {
            const k = window.editor.scale / 64;
            const box = document.querySelector(`.ed-page[data-page="${field.page}"]`).getBoundingClientRect();
            return [box.left + field.x * k, box.top + field.y * k, field.width * k, field.height * k];
        }"""
        was = place_of('float')
        left, top, wide, tall = page.evaluate(screen, was)
        # Away from the window's edges, where the pages would scroll under it.
        page.evaluate("(top) => { const host = document.getElementById('host'); const box = host.getBoundingClientRect(); host.scrollTop += top - (box.top + box.bottom) / 2 + 60; }", top)
        left, top, wide, tall = page.evaluate(screen, was)
        page.mouse.move(left + wide / 2, top + tall / 2)
        page.mouse.down()
        page.mouse.move(left + wide / 2 + 20, top + tall / 2 + 10, steps=4)
        ghost = page.evaluate("document.querySelector('.ed-carried') !== null")
        page.mouse.move(left + wide / 2 + 60, top + tall / 2 + 30, steps=4)
        page.mouse.up()
        now = place_of('float')
        scale = page.evaluate('64 / window.editor.scale')
        check('a field that floats is moved by the mouse', ghost and abs(now['x'] - was['x'] - 60 * scale) < 2 and abs(now['y'] - was['y'] - 30 * scale) < 2 and now['width'] == was['width'] and page.evaluate("document.querySelector('.ed-carried')") is None, (was, now))
        # Its corner may have left the window: the window follows.
        page.evaluate("document.getElementById('host').scrollTop += 200")
        page.wait_for_timeout(100)
        left, top, wide, tall = page.evaluate(screen, now)
        page.mouse.move(left + wide - 3, top + tall - 3)
        page.mouse.down()
        page.mouse.move(left + wide + 27, top + tall + 12, steps=4)
        page.mouse.up()
        larger = place_of('float')
        # The side its block's lines start at stays: the block reads from the right once the Arabic
        # words its other field was filled with stand in its line.
        check('and made larger by its corner', abs(larger['width'] - now['width'] - 30 * scale) < 2 and abs(larger['height'] - now['height'] - 15 * scale) < 2 and larger['y'] == now['y'] and (larger['x'] == now['x'] or larger['x'] + larger['width'] == now['x'] + now['width']), (now, larger))
        # What a corner may do depends on the kind: a date is made wider and no taller, a stamp keeps its shape.
        # In a paragraph of their own, clear of the field that floats over the one before.
        page.evaluate("(() => { for (let n = 0; n < 6; n += 1) window.editor.run('split-block'); window.editor.run('insert-field', { id: 'when', name: 'تاريخ', type: 'date', party: 'p' }); window.editor.run('insert-text', { text: ' ' }); window.editor.run('insert-field', { id: 'seal', name: 'ختم', type: 'stamp', party: 'p' }); })()")
        page.wait_for_timeout(100)
        def drawn_by(name, across, down):
            before = place_of(name)
            left, top, wide, tall = page.evaluate(screen, before)
            page.mouse.move(left + wide - 3, top + tall - 3)
            page.mouse.down()
            page.mouse.move(left + wide - 3 + across, top + tall - 3 + down, steps=4)
            page.mouse.up()
            return before, place_of(name)
        date_was, date_now = drawn_by('when', 30, 20)
        seal_was, seal_now = drawn_by('seal', 40, 0)
        # Taken out again: what follows is about the line as it was.
        page.evaluate("(() => { for (let n = 0; n < 11; n += 1) window.editor.undo(); })()")
        page.wait_for_timeout(100)
        check('a date is drawn wider by its corner and no taller, and a stamp keeps its shape',
              date_was['width'] == 69 * 64 and abs(date_now['width'] - date_was['width'] - 30 * scale) < 2 and date_now['height'] == date_was['height']
              and (seal_was['width'], seal_was['height']) == (12000, 3840) and abs(seal_now['width'] - seal_was['width'] - 40 * scale) < 2 and abs(seal_now['height'] * seal_was['width'] - seal_now['width'] * seal_was['height']) < 2 * seal_was['width'],
              (date_was, date_now, seal_was, seal_now))
        page.keyboard.press('Control+End')
        page.evaluate("window.editor.run('remove-field', { id: 'float' })")
        field_hands(page, place_of, screen, scale)
        if SHOTS:
            page.screenshot(path=f'{SHOTS}/field.png')
        page.keyboard.press('Control+End')
        # A rule: a grey line across the text area.
        page.keyboard.press('Enter')
        page.click('button[data-run="insert-rule"]')
        line = page.evaluate(COLOURED, [state()['pages'] - 1, 0x80, 0x80, 0x80])
        check('a rule is a line across the page', line['width'] > 300 and line['height'] < 3, line)
        page.keyboard.type('after the rule')
        # A clause: a title with its number, counted from the titles before it.
        page.keyboard.press('Enter')
        before = state()['pages']
        page.click('#clause')
        page.keyboard.type('Term')
        page.keyboard.press('Enter')
        page.keyboard.type('One year.')
        page.click('#clause')
        page.keyboard.type('Payment')
        inside = page.evaluate('window.editor.look()')
        check('the caret is in the title of the new clause', inside['kind'] == 'clause-title' and bool(inside['attrs'].get('clause')), inside)
        page.keyboard.press('Shift+Home')
        check('the second title holds what was typed', picked() == 'Payment', picked())
        page.keyboard.press('ArrowUp')
        page.keyboard.press('Home')
        page.keyboard.press('Shift+End')
        check('a new line in a title starts the body of its clause', picked() == 'One year.', picked())
        if SHOTS:
            page.screenshot(path=f'{SHOTS}/clause.png')
        page.click('button[data-run="remove-clause"]')
        page.click('button[data-run="remove-clause"]')
        page.keyboard.press('Control+End')
        # A look and a setting given to everything at once.
        page.keyboard.press('Control+a')
        page.click('button[data-run="toggle-underline"]')
        page.click('button[data-value="center"]')
        whole = page.evaluate('window.editor.look()')
        check('all the text picked over every block has the look', whole['props'].get('underline') is True
              and 'underline' not in whole['mixed'], whole)
        page.keyboard.press('Control+Home')
        check('the first block has the setting too', page.evaluate('window.editor.look()')['attrs'].get('align') == 'center')
        # The sheet is the document's: a narrower one makes every page narrower on screen.
        wide = page.locator('.ed-page').first.bounding_box()['width']
        page.evaluate("window.editor.run('set-page', { 'page-width': 400 * 64 })")
        narrow = page.locator('.ed-page').first.bounding_box()['width']
        check('a narrower sheet is shown narrower', abs(narrow - 400 * pt) < 1 and wide > narrow + 100, (wide, narrow))
        page.keyboard.press('Control+z')
        check('undo brings the sheet back', abs(page.locator('.ed-page').first.bounding_box()['width'] - wide) < 1)
        # A line at the foot of every page with the page's number: ink in the bottom margin.
        foot = lambda: page.evaluate(FOOT, 0)
        check('the bottom margin is empty', foot() == 0, foot())
        page.click('#footer')
        check('the line at the foot of the page is drawn in the bottom margin', foot() > 50, foot())
        # A link: blue ink, and a click with the command key follows it.
        page.keyboard.press('Control+Home')
        page.keyboard.press('Shift+End')
        page.evaluate("window.editor.run('set-link', { value: 'https://example.com/terms' })")
        page.evaluate("() => { window.followed = []; window.editor.onLink = (address) => window.followed.push(address); }")
        # The command key with K asks where the caret's link should lead, showing where it leads now;
        # the whole link then leads there. No answer changes nothing; an empty one takes the link away.
        page.keyboard.press('Home')
        for _ in range(3):
            page.keyboard.press('ArrowRight')
        page.evaluate("() => { window.asked = []; window.answer = 'https://example.com/other'; window.editor.askLink = (now) => { window.asked.push(now); return Promise.resolve(window.answer); }; }")
        page.keyboard.press('Control+k')
        page.wait_for_timeout(100)
        led = page.evaluate("[window.asked, window.editor.look().props.link]")
        page.keyboard.press('End')
        whole = page.evaluate("window.editor.look().props.link")
        page.evaluate("window.answer = null")
        page.keyboard.press('Control+k')
        page.wait_for_timeout(100)
        kept = page.evaluate("[window.asked.length, window.editor.look().props.link]")
        check('the command key with K changes the whole link the caret stands in', led == [['https://example.com/terms'], 'https://example.com/other'] and whole == 'https://example.com/other' and kept == [2, 'https://example.com/other'], (led, whole, kept))
        page.evaluate("window.answer = ''")
        page.keyboard.press('Home')
        for _ in range(3):
            page.keyboard.press('ArrowRight')
        page.keyboard.press('Control+k')
        page.wait_for_timeout(100)
        page.keyboard.press('End')
        page.keyboard.press('ArrowLeft')
        none = page.evaluate("window.editor.look().props.link ?? null")
        page.keyboard.press('Control+z')
        page.keyboard.press('Control+z')
        page.keyboard.press('Home')
        page.keyboard.press('ArrowRight')
        back = page.evaluate("window.editor.look().props.link")
        page.keyboard.press('End')
        page.keyboard.type('!')
        page.keyboard.press('Backspace')
        check('an empty answer takes the link away, and steps back bring it', none is None and back == 'https://example.com/terms', (none, back))
        check('a link is drawn in blue', ink(0)['blue'] > 200, ink(0))
        box = page.locator('.ed-page[data-page="0"]').bounding_box()
        top = ink(0)
        page.mouse.click(box['x'] + top['left'] + 30, box['y'] + top['top'] + 8)
        check('a plain click on a link only puts the caret there', page.evaluate('window.followed') == [])
        page.wait_for_timeout(600)
        page.keyboard.down('Control')
        page.mouse.click(box['x'] + top['left'] + 30, box['y'] + top['top'] + 8)
        page.keyboard.up('Control')
        check('a click with the command key follows it', page.evaluate('window.followed') == ['https://example.com/terms'],
              page.evaluate('window.followed'))
        # A picture is made larger by dragging its lower corner.
        page.keyboard.press('Control+End')
        page.keyboard.press('Enter')
        page.evaluate("window.editor.run('insert-image', { src: '/fixtures/images/red.png', width: 60 * 64, height: 40 * 64 })")
        page.wait_for_timeout(150)
        last_image = lambda: page.evaluate("window.editor.ask('images').pop()")
        drawn = last_image()
        corner = page.evaluate("""(image) => {
            const k = window.editor.scale / 64;
            document.getElementById('host').scrollTop = window.editor.top(image.page) + image.y * k - 200;
            window.editor.draw();
            const box = document.querySelector(`.ed-page[data-page="${image.page}"]`).getBoundingClientRect();
            return [box.left + (image.x + image.width) * k - 3, box.top + (image.y + image.height) * k - 3];
        }""", drawn)
        page.mouse.move(corner[0], corner[1])
        page.mouse.down()
        page.mouse.move(corner[0] + 20, corner[1] + 10, steps=3)
        page.mouse.move(corner[0] + 40, corner[1] + 20, steps=3)
        page.mouse.up()
        page.wait_for_timeout(150)
        bigger = last_image()
        scale = page.evaluate('64 / window.editor.scale')
        # With the shift key its corner is drawn to any shape.
        again = page.evaluate("""(image) => {
            const k = window.editor.scale / 64;
            const box = document.querySelector(`.ed-page[data-page="${image.page}"]`).getBoundingClientRect();
            return [box.left + (image.x + image.width) * k - 3, box.top + (image.y + image.height) * k - 3];
        }""", bigger)
        page.keyboard.down('Shift')
        page.mouse.move(again[0], again[1])
        page.mouse.down()
        page.mouse.move(again[0], again[1] + 15, steps=3)
        page.mouse.move(again[0], again[1] + 30, steps=3)
        page.mouse.up()
        page.keyboard.up('Shift')
        page.wait_for_timeout(150)
        freed = last_image()
        check('a picture is made larger by its corner and keeps its shape, unless the shift key is held', drawn['width'] == 60 * 64 and abs(bigger['width'] - drawn['width'] - 40 * scale) < 3 and abs(bigger['height'] - bigger['width'] * 40 / 60) < 3 and bigger['floats'] is False and abs(freed['width'] - bigger['width']) < 3 and abs(freed['height'] - bigger['height'] - 30 * scale) < 4, (drawn, bigger, freed))
        # A click on a picture picks it: the erase key then takes that picture away and nothing else.
        middle = page.evaluate("""(image) => {
            const k = window.editor.scale / 64;
            const box = document.querySelector(`.ed-page[data-page="${image.page}"]`).getBoundingClientRect();
            return [box.left + (image.x + image.width / 2) * k, box.top + (image.y + image.height / 2) * k];
        }""", bigger)
        many = page.evaluate("window.editor.ask('images').length")
        page.mouse.click(middle[0], middle[1])
        picked = page.evaluate('window.editor.engine.picked_text()')
        page.keyboard.press('Backspace')
        fewer = page.evaluate("window.editor.ask('images').length")
        check('a click on a picture picks it, and the erase key takes it away', picked == '\ufffc' and fewer == many - 1, (picked, many, fewer))
        page.keyboard.press('Control+z')
        check('one step back brings the picture back', page.evaluate("window.editor.ask('images').length") == many)
        # With Alt and Shift the arrow keys move the caret's block a place up or down.
        page.keyboard.press('Control+End')
        page.keyboard.press('Enter')
        page.keyboard.type('moved one')
        page.keyboard.press('Enter')
        page.keyboard.type('moved two')
        page.keyboard.press('Alt+Shift+ArrowUp')
        order = page.evaluate("window.editor.ask('blocks').slice(-2).map((block) => block.text)")
        page.keyboard.press('Alt+Shift+ArrowDown')
        back = page.evaluate("window.editor.ask('blocks').slice(-2).map((block) => block.text)")
        check('Alt, Shift and an arrow move the block up and down', order == ['moved two', 'moved one'] and back == ['moved one', 'moved two'], (order, back))
        # Beside the block under the mouse stands a grip: taken by it, the block is carried to where
        # another stands, as one step.
        spots = page.evaluate("""() => {
            const blocks = window.editor.ask('blocks');
            const [one, two] = blocks.slice(-2);
            const k = window.editor.scale / 64;
            document.getElementById('host').scrollTop = window.editor.top(one.page) + one.y * k - 300;
            window.editor.draw();
            const box = document.querySelector(`.ed-page[data-page="${one.page}"]`).getBoundingClientRect();
            const at = (block, down) => [box.left + block.x * k + 30, box.top + (block.y + block.height * down) * k];
            return { over: at(two, 0.5), above: at(one, 0.2), texts: [one.text, two.text] };
        }""")
        page.mouse.move(spots['over'][0], spots['over'][1])
        page.mouse.move(spots['over'][0] + 2, spots['over'][1])
        grip = page.evaluate("(() => { const grip = document.querySelector('.ed-grip'); if (!grip) return null; const box = grip.getBoundingClientRect(); return [box.left + box.width / 2, box.top + box.height / 2]; })()")
        check('beside the block under the mouse stands a grip', grip is not None and abs(grip[1] - spots['over'][1]) < 20, (grip, spots))
        page.mouse.move(grip[0], grip[1])
        page.mouse.down()
        page.mouse.move(spots['above'][0], spots['above'][1] + 5, steps=4)
        page.mouse.move(spots['above'][0], spots['above'][1], steps=2)
        line = page.evaluate("document.querySelectorAll('.ed-drop').length")
        page.mouse.up()
        carried = page.evaluate("window.editor.ask('blocks').slice(-2).map((block) => block.text)")
        check('taken by the grip, the block is carried above the one before it', line == 1 and spots['texts'] == ['moved one', 'moved two'] and carried == ['moved two', 'moved one'] and page.evaluate("document.querySelectorAll('.ed-drop').length") == 0, (line, spots['texts'], carried))
        page.keyboard.press('Control+z')
        check('one step back puts it back', page.evaluate("window.editor.ask('blocks').slice(-2).map((block) => block.text)") == ['moved one', 'moved two'])
        # A picture the user brings — here a red dot of one pixel, as a file: kept in the document
        # where the application keeps none, and at the application's address where it does; what is
        # no picture is not put in. A picture pasted from the clipboard is put in the same way.
        brought = page.evaluate("""async (base64) => {
            const bytes = Uint8Array.from(atob(base64), (c) => c.charCodeAt(0));
            const file = new File([bytes], 'dot.png', { type: 'image/png' });
            const all = () => window.editor.ask('images');
            const before = all().length;
            const kept = await window.editor.insertPicture(file);
            // A dot of one pixel stands one point wide: 64 of the engine's units.
            const inside = all().filter((image) => image.width === 64 && image.height === 64 && image.src !== '/fixtures/images/red.png?as=dot.png').length;
            window.editor.upload = async (given) => `/fixtures/images/red.png?as=${given.name}`;
            const sent = await window.editor.insertPicture(file);
            const refused = await window.editor.insertPicture(new File(['x'], 'notes.txt', { type: 'text/plain' }));
            const carried = new DataTransfer();
            carried.items.add(file);
            document.querySelector('.ed-input').dispatchEvent(new ClipboardEvent('paste', { clipboardData: carried, cancelable: true }));
            await new Promise((done) => setTimeout(done, 200));
            window.editor.upload = null;
            const uploaded = all().filter((image) => image.src === '/fixtures/images/red.png?as=dot.png').length;
            return { kept, sent, refused, inside, uploaded, more: all().length - before };
        }""", 'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8DwHwAFBQIAX8jx0gAAAABJRU5ErkJggg==')
        check('a picture the user brings is put in: kept in the document, or where the application keeps it', brought == {'kept': True, 'sent': True, 'refused': False, 'inside': 1, 'uploaded': 2, 'more': 3}, brought)
        # The edge between two columns of a table is dragged: the column grows, its neighbour gives way.
        page.keyboard.press('Control+End')
        page.keyboard.press('Enter')
        page.evaluate("window.editor.run('insert-table', { rows: 2, cols: 2 })")
        page.wait_for_timeout(100)
        cells = lambda: page.evaluate("(() => { const all = window.editor.ask('cells'); const last = Math.max(...all.map((cell) => cell.table)); return all.filter((cell) => cell.table === last); })()")
        before = cells()
        first = before[0]
        # The edge the first column ends at: its right one, or its left in a table that starts at the right.
        way = -1 if before[1]['x'] < first['x'] else 1
        edge = page.evaluate("""([cell, way]) => {
            const k = window.editor.scale / 64;
            document.getElementById('host').scrollTop = window.editor.top(cell.page) + cell.y * k - 200;
            window.editor.draw();
            const box = document.querySelector(`.ed-page[data-page="${cell.page}"]`).getBoundingClientRect();
            return [box.left + (way > 0 ? cell.x + cell.width : cell.x) * k, box.top + (cell.y + cell.height / 2) * k];
        }""", [first, way])
        page.mouse.move(edge[0], edge[1])
        pointer = page.evaluate("document.querySelector('.ed-pages').style.cursor")
        page.mouse.down()
        page.mouse.move(edge[0] + way * 15, edge[1], steps=3)
        page.mouse.move(edge[0] + way * 30, edge[1], steps=3)
        page.mouse.up()
        page.wait_for_timeout(100)
        after = cells()
        grown = after[0]['width'] - first['width']
        scale = page.evaluate('64 / window.editor.scale')
        check('the edge of a column is dragged to make it wider', pointer == 'col-resize' and abs(grown - 30 * scale) < 3 and abs((before[1]['width'] - after[1]['width']) - grown) < 3 and after[2]['width'] == after[0]['width'], (pointer, grown, before[:2], after[:2]))
        page.mouse.move(edge[0] - way * 60, edge[1])
        check('away from an edge the pointer is as over text', page.evaluate("document.querySelector('.ed-pages').style.cursor") == '')
        # The line under a row is dragged: the row is as tall as it was let go at, its neighbour as before.
        low = page.evaluate("""(cell) => {
            const k = window.editor.scale / 64;
            const box = document.querySelector(`.ed-page[data-page="${cell.page}"]`).getBoundingClientRect();
            return [box.left + (cell.x + cell.width / 2) * k, box.top + (cell.y + cell.height) * k];
        }""", after[0])
        page.mouse.move(low[0], low[1])
        pointer = page.evaluate("document.querySelector('.ed-pages').style.cursor")
        page.mouse.down()
        page.mouse.move(low[0], low[1] + 20, steps=3)
        # Pages made meanwhile, as between any two doings, do not let go of the line.
        page.evaluate("window.editor.send(new window.wire.Request().layout(1))")
        page.mouse.move(low[0], low[1] + 40, steps=3)
        page.mouse.up()
        page.wait_for_timeout(100)
        tall = cells()
        taller = tall[2]['y'] - after[2]['y']
        check('the line under a row is dragged to make it taller', pointer == 'row-resize' and abs(taller - 40 * scale) < 3 and tall[0]['y'] == after[0]['y'] and tall[3]['y'] == tall[2]['y'] and tall[2]['height'] == after[2]['height'], (pointer, taller, after[0], tall[0], after[2], tall[2]))
        page.mouse.move(low[0], low[1] - 12)
        # A small picture of a page, for a strip of pages beside the document, and going to a page.
        small = page.evaluate("""() => {
            const canvas = document.createElement('canvas');
            document.body.append(canvas);
            const made = window.editor.thumbnail(0, canvas, 120);
            const data = canvas.getContext('2d').getImageData(0, 0, canvas.width, canvas.height).data;
            let ink = 0;
            for (let at = 0; at < data.length; at += 4) if (data[at] < 128) ink += 1;
            const none = window.editor.thumbnail(window.editor.state.pages, canvas, 120);
            const size = [canvas.clientWidth, Math.round(canvas.clientHeight)];
            canvas.remove();
            return { made, none, ink, size };
        }""")
        check('a page is drawn small for a strip of pages', small['made'] is True and small['none'] is False and small['ink'] > 50 and small['size'] == [120, 170], small)
        page.evaluate('window.editor.revealPage(2)')
        shown = page.evaluate("document.querySelector('.ed-page[data-page=\"2\"]').getBoundingClientRect().top - document.getElementById('host').getBoundingClientRect().top")
        check('and the window goes to a page asked for', abs(shown - 16) < 2, shown)
        page.evaluate('window.editor.revealPage(0)')
        # What the application shows with its documents and is no part of them: a picture behind every
        # page, and a cover before the first.
        corner = """() => {
            const canvas = document.querySelector('.ed-page:not(.ed-cover) canvas');
            return [...canvas.getContext('2d').getImageData(3, 3, 1, 1).data].slice(0, 3);
        }"""
        plain = page.evaluate(corner)
        page.evaluate("window.editor.setBackdrop('/fixtures/images/red.png')")
        page.wait_for_function("window.editor.picture('/fixtures/images/red.png').ready")
        page.wait_for_timeout(100)
        behind = page.evaluate(corner)
        check('a picture the application gives is drawn behind every page', plain == [255, 255, 255] and behind[0] > 150 and behind[1] < 60, (plain, behind))
        page.evaluate("window.editor.setBackdrop(null)")
        check('and taken away again', page.evaluate(corner) == [255, 255, 255])
        page.keyboard.press('Control+Home')
        was = page.evaluate("[window.editor.top(0), window.editor.state.caret, window.editor.state.pages]")
        page.evaluate("window.editor.setCover('/fixtures/images/red.png')")
        cover = page.evaluate("""() => {
            const sheet = document.querySelector('.ed-cover');
            const top = Number.parseFloat(sheet.style.top);
            return [window.editor.top(0), sheet.getBoundingClientRect().height, window.editor.top(0) - top, window.editor.state.pages];
        }""")
        check('a cover stands before the first page as a sheet of its own', cover[0] > was[0] + cover[1] - 1 and abs(cover[2] - (cover[1] + 16)) < 1 and cover[3] == was[2], (was, cover))
        # A click on the first page's text still lands where it stood: the end of its first line.
        page.keyboard.press('End')
        there = page.evaluate('window.editor.state.caret')
        page.keyboard.press('Control+End')
        page.keyboard.press('Control+Home')
        page.evaluate("document.getElementById('host').scrollTop = window.editor.top(0) - 20")
        page.wait_for_timeout(100)
        spot = page.evaluate("""(caret) => {
            const k = window.editor.scale / 64;
            const box = document.querySelector('.ed-page[data-page="0"]').getBoundingClientRect();
            return [box.left + caret.x * k + 1, box.top + (caret.y + caret.height / 2) * k];
        }""", there)
        page.mouse.click(spot[0], spot[1])
        check('a click below the cover lands on the text it shows', page.evaluate('window.editor.state.caret') == there, (page.evaluate('window.editor.state.caret'), there))
        page.evaluate("window.editor.setCover(null)")
        check('without it the first page is first again', page.evaluate("[window.editor.top(0), document.querySelector('.ed-cover')]") == [was[0], None])
        # What the application lays over text it knows by a block's name, and going to that block.
        page.keyboard.press('Control+End')
        page.keyboard.press('Enter')
        page.keyboard.type('marked words here')
        page.evaluate("window.editor.run('set-ref', { value: 'note-7' })")
        last = state()['pages'] - 1
        none = page.evaluate(COLOURED, [last, 0x12, 0xB8, 0x86])
        shown = page.evaluate("window.editor.mark('notes', [{ ref: 'note-7', from: 7, to: 12, color: 0x12b886ff }, { ref: 'nobody' }])")
        laid = page.evaluate(COLOURED, [last, 0x12, 0xB8, 0x86])
        check('the application lays a colour over words of a block it names', shown == 1 and none['count'] == 0 and laid['count'] > 200 and laid['height'] > 10 * pt, (shown, none, laid))
        told = page.evaluate("window.editor.ask('blocks', { ref: 'note-7' })")
        check('and reads the block by its name', len(told) == 1 and told[0]['text'] == 'marked words here' and told[0]['kind'] == 'paragraph' and told[0]['page'] == last, told)
        page.evaluate("document.getElementById('host').scrollTop = 0")
        went = page.evaluate("[window.editor.revealBlock('note-7'), window.editor.revealBlock('nobody'), document.getElementById('host').scrollTop]")
        check('and goes to it', went[0] is True and went[1] is False and went[2] > 500, went)
        page.evaluate("window.editor.mark('notes')")
        check('taken away, the colour is gone', page.evaluate(COLOURED, [last, 0x12, 0xB8, 0x86])['count'] == 0)
        # The pages shown larger and smaller: the same page, the same places, what was at the top of
        # the window still there.
        page.keyboard.press('Control+Home')
        page.keyboard.press('Control+End')
        measure = """() => {
            const host = document.getElementById('host');
            const element = document.querySelector('.ed-page');
            const first = Number(element.dataset.page);
            return { zoom: window.editor.zoom, width: element.getBoundingClientRect().width, first,
                down: (host.scrollTop - window.editor.top(first)) / window.editor.scale,
                caret: window.editor.state.caret, pages: window.editor.state.pages };
        }"""
        before = page.evaluate(measure)
        page.evaluate('window.editor.setZoom(2)')
        larger = page.evaluate(measure)
        check('the pages are shown twice as large', larger['zoom'] == 2 and abs(larger['width'] - 2 * before['width']) < 1, (before, larger))
        check('with the same pages and the same caret', (larger['pages'], larger['caret']) == (before['pages'], before['caret']), (before, larger))
        check('and what was at the top of the window is still there', larger['first'] == before['first'] and abs(larger['down'] - before['down']) < 1, (before, larger))
        # A click lands on the same text at any size: the caret is sent away, then put back by a click
        # where it stood, in pages shown at half their size.
        page.evaluate('window.editor.setZoom(0.5)')
        page.keyboard.press('Control+Home')
        away = page.evaluate('window.editor.state.caret')
        page.keyboard.press('Control+End')
        page.keyboard.press('Control+Home')
        page.evaluate("(number) => window.editor.revealPage(number)", before['caret']['page'])
        page.wait_for_selector(f".ed-page[data-page=\"{before['caret']['page']}\"]", state='attached')
        # Every page is made and drawn before the place is measured: none grows under the click.
        page.wait_for_function('window.editor.state.complete')
        page.wait_for_timeout(300)
        page.evaluate("new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done)))")
        spot = page.evaluate("""(caret) => {
            const k = window.editor.scale / 64;
            const box = document.querySelector(`.ed-page[data-page="${caret.page}"]`).getBoundingClientRect();
            return [box.left + caret.x * k + 1, box.top + (caret.y + caret.height / 2) * k];
        }""", before['caret'])
        page.mouse.click(spot[0], spot[1])
        clicked = page.evaluate('window.editor.state.caret')
        check('a click finds the same place in pages shown smaller', away != before['caret'] and clicked == before['caret'], (away, clicked, before['caret']))
        page.evaluate('window.editor.setZoom(100)')
        most = page.evaluate('window.editor.zoom')
        page.evaluate('window.editor.setZoom(0.01)')
        least = page.evaluate('window.editor.zoom')
        check('no larger than four times and no smaller than a quarter', (most, least) == (4, 0.25), (most, least))
        page.evaluate('window.editor.setZoom(1)')
        again = page.evaluate(measure)
        check('back at their true size the pages are as they were', abs(again['width'] - before['width']) < 1 and again['caret'] == before['caret'], (before, again))
        # The head of the pages is written in where it stands: a click on it, and what is typed is the
        # head's, not the text's.
        page.evaluate("window.editor.run('add-page-head', { text: 'Head' })")
        page.evaluate("window.editor.revealPage(1)")
        page.wait_for_timeout(150)
        body_before = page.evaluate("""() => {
            const { Request, MOTION } = window.wire;
            window.editor.send(new Request().press(MOTION.docStart, false).press(MOTION.docEnd, true));
            return window.editor.engine.picked_text().length;
        }""")
        sheet2 = page.evaluate("(() => { const box = document.querySelector('.ed-page[data-page=\"1\"]').getBoundingClientRect(); return [box.left, box.top]; })()")
        page.mouse.click(sheet2[0] + 82 * pt, sheet2[1] + 42 * pt)
        page.keyboard.type('!')
        page.keyboard.press('Control+a')
        head_text = page.evaluate('window.editor.engine.picked_text()')
        where = page.evaluate('window.editor.state.caret')
        page.keyboard.press('ArrowRight')
        page.mouse.click(sheet2[0] + 82 * pt, sheet2[1] + 300 * pt)
        body_after = page.evaluate("""() => {
            const { Request, MOTION } = window.wire;
            window.editor.send(new Request().press(MOTION.docStart, false).press(MOTION.docEnd, true));
            return window.editor.engine.picked_text().length;
        }""")
        check('the head of the pages is written in where it stands', sorted(head_text) == sorted('Head!') and where['page'] == 1 and where['y'] < 72 * 64 and body_after == body_before, (head_text, where, body_before, body_after))
        page.evaluate("window.editor.run('remove-page-head')")
        # Text composed by the keyboard — a word spelt out before it is chosen — stands in the document
        # while it changes, through the browser's own way of composing.
        page.keyboard.press('Control+End')
        page.keyboard.press('Enter')
        page.keyboard.type('x')
        last_line = lambda: page.evaluate("""() => {
            const { Request, MOTION } = window.wire;
            window.editor.send(new Request().press(MOTION.lineStart, true));
            const text = window.editor.engine.picked_text();
            window.editor.send(new Request().press(MOTION.right, false));
            return text;
        }""")
        # What a keyboard composes is sent here the way Chromium's own tools send it: tried there only.
        if chromium:
            ime = page.context.new_cdp_session(page)
            compose = lambda text: ime.send('Input.imeSetComposition', {'text': text, 'selectionStart': len(text), 'selectionEnd': len(text)})
            compose('か')
            first = last_line()
            compose('かん')
            compose('かんじ')
            spelt = last_line()
            check('text being composed is seen as it changes', (first, spelt) == ('xか', 'xかんじ'), (first, spelt))
            # What is being composed has a line under it, from where composing began to the caret, and
            # none once it is chosen.
            dark = """() => {
                const editor = window.editor;
                const { caret } = editor.state;
                const from = editor.under ?? window.underWas;
                window.underWas = from;
                const canvas = editor.shown.get(caret.page).main;
                const k = canvas.width / editor.pageWidth * editor.scale / 64;
                const [left, right] = [Math.min(from.x, caret.x) * k, Math.max(from.x, caret.x) * k];
                const y = Math.round((caret.y + caret.height) * k) - 1;
                const row = (x0, x1) => { const data = canvas.getContext('2d').getImageData(Math.round(x0), y, Math.max(1, Math.round(x1 - x0)), 1).data; let n = 0; for (let i = 0; i < data.length; i += 4) { if (data[i] < 80 && data[i + 1] < 80 && data[i + 2] < 80) n += 1; } return n / (data.length / 4); };
                return [row(left + 1, right - 1), row(right + 4, right + 40), right - left];
            }"""
            lined = page.evaluate(dark)
            ime.send('Input.insertText', {'text': '漢字'})
            plain = page.evaluate(dark)
            check('what is being composed has a line under it, and none once chosen', lined[0] > 0.95 and lined[1] == 0 and lined[2] > 20 and plain[0] < 0.5, (lined, plain))
            page.wait_for_timeout(50)
            chosen = last_line()
            check('and the word chosen takes its place, once', chosen == 'x漢字', chosen)
            page.keyboard.type('y')
            check('typing goes on after it', last_line() == 'x漢字y', last_line())
            compose('é')
            compose('')
            ime.send('Input.insertText', {'text': ''})
            page.wait_for_timeout(50)
            check('a composition given up leaves nothing', last_line() == 'x漢字y', last_line())
            # Typed, composed and chosen without the caret being put anywhere between: one step to undo.
            page.keyboard.type('q')
            compose('か')
            compose('かん')
            ime.send('Input.insertText', {'text': '漢'})
            page.wait_for_timeout(50)
            page.keyboard.press('Control+z')
            check('one step back takes the composed text with the typing', last_line() == 'x漢字y', last_line())
        # Suggesting: what is written is listed as a suggestion with where it stands, and is laid over
        # in green; accepted, it is plain text and nothing is listed.
        page.evaluate("() => { window.editor.suggest(true, 'Ann'); }")
        page.keyboard.press('Control+End')
        page.keyboard.type(' suggested')
        open_ones = page.evaluate("window.editor.ask('suggestions')")
        green = page.evaluate("(() => { const marks = window.wire.overlay(window.editor.engine.overlay(window.editor.state.caret.page)); return marks.behind.filter((item) => item.fill && item.fill.startsWith('rgb(28 126 214')).length; })()")
        check('what is written while suggesting is a suggestion, listed and laid over in its maker\'s colour', len(open_ones) == 1 and open_ones[0]['inserted'] == ' suggested' and open_ones[0]['who'] == 'Ann' and open_ones[0]['color'] == 0x1C7ED6FF and 'x' in open_ones[0] and green >= 1, (open_ones, green))
        page.evaluate("() => { window.editor.run('accept-suggestion'); window.editor.suggest(false); }")
        page.keyboard.type('!')
        closed = page.evaluate("[window.editor.ask('suggestions').length, window.editor.engine.picked_text()]")
        check('accepted, it is text like any other, and writing goes on unsuggested', closed[0] == 0 and last_line().endswith(' suggested!'), (closed, last_line()))
        # The outline for a panel beside the pages: a title is told with its level, its number and
        # the page it stands on; made a paragraph again, it is no longer in it.
        before = page.evaluate("window.editor.ask('titles').length")
        page.evaluate("() => { window.editor.run('set-heading', { level: 2 }); window.editor.run('set-heading-numbered', { value: true }); }")
        outline = page.evaluate("window.editor.ask('titles')")
        mine = outline[-1] if outline else {}
        where = page.evaluate("window.editor.state.caret.page")
        check('the outline tells a title with its level, its number and where it stands', len(outline) == before + 1 and mine.get('level') == 2 and mine.get('number', '').endswith('.') and mine.get('text', '').endswith(' suggested!') and mine.get('page') == where and 'y' in mine, (before, mine, where))
        page.evaluate("window.editor.run('set-heading', {})")
        check('made a paragraph again, it is in the outline no longer', page.evaluate("window.editor.ask('titles').length") == before, before)
        # The editor's own box asks for a link's address: written and taken with Enter, it is the
        # link of what is picked; asked again inside the link, its button takes the link away.
        page.evaluate("delete window.editor.askLink")
        page.keyboard.press('Control+End')
        page.keyboard.press('Enter')
        page.keyboard.type('boxed link')
        page.keyboard.press('Shift+Home')
        page.keyboard.press('Control+k')
        page.wait_for_selector('.ed-ask input')
        empty = page.evaluate("[document.activeElement === document.querySelector('.ed-ask input'), document.querySelector('.ed-ask input').value, document.querySelectorAll('.ed-ask button').length]")
        page.keyboard.type('https://example.com/boxed')
        page.keyboard.press('Enter')
        page.wait_for_timeout(100)
        page.keyboard.press('Home')
        page.keyboard.press('ArrowRight')
        made = page.evaluate("[window.editor.look().props.link, document.querySelector('.ed-ask') === null, window.editor.focused]")
        page.keyboard.press('Control+k')
        page.wait_for_selector('.ed-ask input')
        shown = page.evaluate("[document.querySelector('.ed-ask input').value, document.querySelectorAll('.ed-ask button').length]")
        page.keyboard.press('Escape')
        page.wait_for_timeout(50)
        kept = page.evaluate("[window.editor.look().props.link, document.querySelector('.ed-ask') === null]")
        page.keyboard.press('Control+k')
        page.wait_for_selector('.ed-ask button[data-does=\"remove\"]')
        page.click('.ed-ask button[data-does="remove"]')
        page.wait_for_timeout(100)
        gone = page.evaluate("window.editor.look().props.link ?? null")
        check('the editor asks for a link in a box of its own: written, kept on Escape, taken away by its button', empty == [True, '', 1] and made == ['https://example.com/boxed', True, True] and shown == ['https://example.com/boxed', 2] and kept == ['https://example.com/boxed', True] and gone is None, (empty, made, shown, kept, gone))
        # An address pasted over picked words makes them lead there; pasted at a caret it is words.
        page.keyboard.press('Control+End')
        page.keyboard.press('Enter')
        page.keyboard.type('linked by pasting')
        page.keyboard.press('Shift+Home')
        only_text = """(text) => {
            const data = new DataTransfer();
            data.setData('text/plain', text);
            document.querySelector('.ed-input').dispatchEvent(new ClipboardEvent('paste', { clipboardData: data, cancelable: true }));
        }"""
        page.evaluate(only_text, 'https://example.com/pasted')
        page.keyboard.press('Home')
        page.keyboard.press('ArrowRight')
        over = page.evaluate("[window.editor.look().props.link, window.editor.ask('blocks').slice(-1)[0].text]")
        page.keyboard.press('End')
        page.evaluate(only_text, ' https://example.com/words')
        at_caret = page.evaluate("window.editor.ask('blocks').slice(-1)[0].text")
        check('an address pasted over picked words makes them a link; at a caret it is words', over == ['https://example.com/pasted', 'linked by pasting'] and at_caret == 'linked by pasting https://example.com/words', (over, at_caret))
        # Lines pasted as words alone that each start as an item does are a list; other lines are words.
        page.keyboard.press('Enter')
        page.evaluate(only_text, '1. first\n2) second\r\n\n3. third <b>')
        numbered = page.evaluate("[window.editor.ask('blocks').slice(-3).map((block) => block.text), window.editor.look().attrs.list]")
        page.evaluate("window.editor.undo()")
        page.evaluate(only_text, '- a point\n• another')
        pointed = page.evaluate("[window.editor.ask('blocks').slice(-2).map((block) => block.text), window.editor.look().attrs.list]")
        page.evaluate("window.editor.undo()")
        # Lines that end as another system ends them are a list all the same, and the end after the last starts no item.
        page.evaluate(only_text, '1. alpha\r\n2. beta\r\n')
        ended = page.evaluate("[window.editor.ask('blocks').slice(-2).map((block) => block.text), window.editor.look().attrs.list]")
        page.evaluate("window.editor.undo()")
        page.evaluate(only_text, '5. Payment\n6. Term')
        from_five = page.evaluate("[window.editor.ask('blocks').slice(-2).map((block) => block.text), window.editor.look().attrs.list ?? null]")
        page.evaluate("window.editor.undo()")
        page.evaluate(only_text, '1. only one line')
        one = page.evaluate("[window.editor.ask('blocks').slice(-1)[0].text, window.editor.look().attrs.list ?? null]")
        page.evaluate("window.editor.undo()")
        page.evaluate(only_text, 'Dear all\n2. is not a list')
        mixed = page.evaluate("[window.editor.ask('blocks').slice(-2).map((block) => block.text), window.editor.look().attrs.list ?? null]")
        page.evaluate("window.editor.undo()")
        page.evaluate("window.editor.undo()")
        # Signs around pasted words are looks, and addresses among them lead there; signs that hug no words stay.
        page.keyboard.press('Enter')
        page.evaluate(only_text, 'Pay **now** or _later_, see https://example.com/terms. And 2 * 3 * 4 with a_b_c.')
        signed = page.evaluate("""(() => {
            const view = window.editor;
            const text = view.ask('blocks').slice(-1)[0].text;
            const html = view.html();
            return [text, html.includes('<b>now</b>'), html.includes('<i>later</i>'), html.includes('href="https://example.com/terms"'), /<i>[^<]*3/.test(html)];
        })()""")
        page.evaluate("window.editor.undo()")
        page.evaluate("window.editor.undo()")
        # An address between pointed brackets is itself, and the brackets stay; lines with two
        # spaces together or a tab, and several lines that are no list, go in as they were written.
        page.keyboard.press('Enter')
        page.evaluate(only_text, 'see <https://example.com/a?b=1&c=2> now')
        bracketed = page.evaluate("""[window.editor.ask('blocks').slice(-1)[0].text, window.editor.html().includes('href="https://example.com/a?b=1&amp;c=2"')]""")
        page.evaluate("window.editor.undo()")
        page.evaluate(only_text, 'keep  two **x**\n\tand a tab')
        as_written = page.evaluate("window.editor.ask('blocks').slice(-2).map((block) => block.text)")
        page.evaluate("window.editor.undo()")
        page.evaluate(only_text, 'see https://example.com/x\nand **this** too')
        two_lines = page.evaluate("""[window.editor.ask('blocks').slice(-2).map((block) => block.text), window.editor.html().includes('href="https://example.com/x"'), window.editor.html().includes('<b>this</b>')]""")
        page.evaluate("window.editor.undo()")
        page.evaluate("window.editor.undo()")
        page.evaluate("window.editor.undo()")
        check('signs around pasted words are looks and addresses among them are links; signs that hug no words stay signs',
              signed == ['Pay now or later, see https://example.com/terms. And 2 * 3 * 4 with a_b_c.', True, True, True, False]
              and bracketed == ['see <https://example.com/a?b=1&c=2> now', True] and as_written == ['keep  two **x**', '\tand a tab']
              and two_lines == [['see https://example.com/x', 'and this too'], True, True], (signed, bracketed, as_written, two_lines))
        check('lines pasted as words that each start as an item does are a list, numbered or of points; other lines stay words',
              numbered == [['first', 'second', 'third <b>'], 'decimal'] and pointed == [['a point', 'another'], 'bullet']
              and ended == [['alpha', 'beta'], 'decimal']
              and one == ['1. only one line', None] and mixed == [['Dear all', '2. is not a list'], None]
              and from_five == [['5. Payment', '6. Term'], None], (numbered, pointed, ended, one, mixed, from_five))
        # A page learns what stands before the caret in its block: a sign typed at the start of a
        # line opens its menu. Keys show the pages larger, smaller, and as they are.
        page.keyboard.press('Enter')
        page.keyboard.type('/')
        slash = page.evaluate("[window.editor.before(), window.editor.state.caret !== null]")
        page.keyboard.type('ta')
        more = page.evaluate("window.editor.before()")
        page.keyboard.press('Shift+ArrowLeft')
        picked_before = page.evaluate("window.editor.before()")
        for _ in range(3):
            page.keyboard.press('Backspace')
        check('a page is told what stands before the caret in its block', slash == ['/', True] and more == '/ta' and picked_before == '' and page.evaluate("window.editor.before()") == '', (slash, more, picked_before))
        zoomed = []
        for key in ['Control+Equal', 'Control+Minus', 'Control+Minus', 'Control+Digit0']:
            page.keyboard.press(key)
            zoomed.append(round(page.evaluate('window.editor.zoom'), 3))
        check('keys show the pages larger, smaller, and as they are', zoomed == [1.1, 1.0, 0.909, 1.0], zoomed)
        # A picture that floats is taken hold of anywhere and moved by the mouse.
        page.keyboard.press('Control+End')
        page.keyboard.press('Enter')
        page.keyboard.type('beside a picture')
        page.evaluate("window.editor.run('insert-image', { src: '/fixtures/images/red.png', width: 60 * 64, height: 40 * 64, x: 200 * 64, y: 0, alt: 'floating' })")
        page.wait_for_timeout(100)
        floating = lambda: page.evaluate("window.editor.ask('images').find((image) => image.alt === 'floating')")
        was = floating()
        spot = page.evaluate("""(image) => {
            const k = window.editor.scale / 64;
            document.getElementById('host').scrollTop = window.editor.top(image.page) + image.y * k - 250;
            window.editor.draw();
            const box = document.querySelector(`.ed-page[data-page="${image.page}"]`).getBoundingClientRect();
            return [box.left + (image.x + image.width / 2) * k, box.top + (image.y + image.height / 2) * k];
        }""", was)
        page.mouse.move(spot[0], spot[1])
        page.mouse.down()
        page.mouse.move(spot[0] - 20, spot[1] + 15, steps=3)
        page.mouse.move(spot[0] - 50, spot[1] + 30, steps=3)
        page.mouse.up()
        page.wait_for_timeout(100)
        now = floating()
        per = page.evaluate('64 / window.editor.scale')
        check('a picture that floats is moved by the mouse', was['floats'] and abs(now['x'] - was['x'] + 50 * per) < 3 and abs(now['y'] - was['y'] - 30 * per) < 3 and now['width'] == was['width'] and now['floats'], (was, now))
        # By its lower corner it is made larger, and stays where it stands.
        corner = page.evaluate("""(image) => {
            const k = window.editor.scale / 64;
            const box = document.querySelector(`.ed-page[data-page="${image.page}"]`).getBoundingClientRect();
            return [box.left + (image.x + image.width) * k - 3, box.top + (image.y + image.height) * k - 3];
        }""", now)
        page.mouse.move(corner[0], corner[1])
        page.mouse.down()
        page.mouse.move(corner[0] + 15, corner[1] + 10, steps=3)
        page.mouse.move(corner[0] + 30, corner[1] + 20, steps=3)
        page.mouse.up()
        page.wait_for_timeout(100)
        grown = floating()
        check('and made larger by its lower corner', abs(grown['width'] - now['width'] - 30 * per) < 3 and abs(grown['height'] - now['height'] - 20 * per) < 3 and (grown['x'], grown['y']) == (now['x'], now['y']) and grown['floats'], (now, grown))
        # Keys for a title's level, a list and where the lines stand.
        page.keyboard.press('Control+End')
        page.keyboard.press('Enter')
        page.keyboard.type('keyed')
        page.keyboard.press('Control+Alt+Digit3')
        titled = page.evaluate("window.editor.ask('titles').slice(-1)[0]")
        page.keyboard.press('Control+Alt+Digit0')
        plain = page.evaluate("window.editor.ask('titles').filter((title) => title.text === 'keyed').length")
        page.keyboard.press('Control+Shift+Digit7')
        listed = page.evaluate("window.editor.look().attrs.list")
        page.keyboard.press('Control+Shift+Digit8')
        dotted = page.evaluate("window.editor.look().attrs.list")
        page.keyboard.press('Control+Shift+Digit8')
        page.keyboard.press('Control+Shift+KeyE')
        middle = page.evaluate("window.editor.look().attrs.align")
        page.keyboard.press('Control+Shift+KeyL')
        check('keys make a title of a level, a list, and say where the lines stand', (titled['text'], titled['level'], plain, listed, dotted, middle) == ('keyed', 3, 0, 'decimal', 'bullet', 'center') and page.evaluate("window.editor.look().attrs.list ?? null") is None, (titled, plain, listed, dotted, middle))
        # What a clipboard holds as HTML goes in with its looks: a title, bold words, a link, items
        # of a list and a table — and nothing of a script.
        page.keyboard.press('Control+End')
        page.keyboard.press('Enter')
        paste = """([html, text]) => {
            const data = new DataTransfer();
            data.setData('text/html', html);
            data.setData('text/plain', text);
            document.querySelector('.ed-input').dispatchEvent(new ClipboardEvent('paste', { clipboardData: data, cancelable: true }));
        }"""
        texts = lambda: page.evaluate("window.editor.ask('blocks').map((block) => block.text)")
        cells_before = page.evaluate("window.editor.ask('cells').length")
        html = '<meta charset="utf-8"><h2>Head</h2><script>window.hacked = 1</script><p>plain <b>bold</b>\n   <a href="https://example.com/z"><span style="color: rgb(17, 85, 204)">go</span></a></p><ul><li>one</li><li><span style="font-weight:700">two</span><img src="/fixtures/images/red.png" width="40" height="20" alt="red"><img src="javascript:alert(1)"></li></ul><table><tbody><tr><td>a</td><td><p>b</p></td></tr></tbody></table>'
        page.evaluate(paste, [html, 'words only'])
        page.wait_for_timeout(100)
        got = texts()
        tail = [text for text in got[-8:] if text]
        outline = page.evaluate("window.editor.ask('titles')")
        cells_after = page.evaluate("window.editor.ask('cells').length")
        seen = page.evaluate("window.editor.ask('images').filter((image) => image.alt === 'red').length")
        check('a picture in the HTML goes in as a picture, with what it shows in words', seen == 1, seen)
        tail = [text.replace('\ufffc', '') for text in tail]
        check('HTML on the clipboard goes in as a title, text, items of a list and a table', tail[-6:] == ['Head', 'plain bold go', 'one', 'two', 'a', 'b'] and outline[-1]['text'] == 'Head' and outline[-1]['level'] == 2 and cells_after == cells_before + 2 and page.evaluate('window.hacked === undefined'), (tail, outline[-1], cells_before, cells_after))
        # Copied, it is HTML again with those looks; that HTML put in once more gives the same blocks.
        page.keyboard.press('Control+End')
        page.keyboard.press('Control+Shift+Home')
        copied = page.evaluate("""() => {
            const data = new DataTransfer();
            document.querySelector('.ed-input').dispatchEvent(new ClipboardEvent('copy', { clipboardData: data, cancelable: true }));
            return data.getData('text/html');
        }""")
        start = copied.find('<h2 dir="ltr">Head</h2>')
        again = copied[start:]
        check('what is copied is HTML with its looks', start > 0 and '<b>bold</b>' in again and '<a href="https://example.com/z">go</a>' in again and '<ul><li dir="ltr">one</li><li dir="ltr"><b>two</b><img src="/fixtures/images/red.png" width="40" height="20" alt="red"></li></ul>' in again and '<table dir="rtl"><tr><td><p dir="ltr">a</p></td><td><p dir="ltr">b</p></td></tr></table>' in again, again[:600])
        page.keyboard.press('Control+End')
        count = len(texts())
        page.evaluate(paste, [again, 'words only'])
        page.wait_for_timeout(100)
        twice = [text.replace('\ufffc', '') for text in texts()[count - 1:] if text]
        check('copied here and put in again, the same blocks stand twice', twice[:6] == ['Head', 'plain bold go', 'one', 'two', 'a', 'b'], twice)
        # A Word file is read in the page and put in with its titles, lists, table, looks and link.
        # The file is made here by LibreOffice out of HTML, so that it is a file another program wrote.
        office = next((name for name in ['soffice', 'libreoffice'] if subprocess.run(['which', name], capture_output=True).returncode == 0), None)
        if office is None:
            print('web-test: no LibreOffice here, a Word file is not read')
        else:
            with tempfile.TemporaryDirectory() as made:
                source = os.path.join(made, 'from-word.html')
                with open(source, 'w', encoding='utf-8') as out:
                    out.write('<html><head><meta charset="utf-8"></head><body><h1>Lease</h1><p>The <b>tenant</b> pays <a href="https://example.com/rent">the rent</a>.</p><ol><li>first</li><li>second</li></ol><ul><li>dot</li></ul><table border="1"><tr><td>Month</td><td>Sum</td></tr><tr><td>May</td><td><i>100</i></td></tr><tr><td colspan="2">Total</td></tr></table><p dir="rtl" style="text-align:center">عقد إيجار</p></body></html>')
                subprocess.run([office, '--headless', '--convert-to', 'docx:MS Word 2007 XML', '--outdir', made, source], capture_output=True, timeout=180, env={**os.environ, 'HOME': made})
                with open(os.path.join(made, 'from-word.docx'), 'rb') as file:
                    packed = base64.b64encode(file.read()).decode()
            page.keyboard.press('Control+End')
            page.keyboard.press('Enter')
            count = len(texts())
            titles_before = page.evaluate("window.editor.ask('titles').length")
            cells_before = page.evaluate("window.editor.ask('cells').length")
            done = page.evaluate("""async (packed) => {
                const bytes = Uint8Array.from(atob(packed), (letter) => letter.charCodeAt(0));
                return window.editor.bringWord(new Blob([bytes]));
            }""", packed)
            page.wait_for_timeout(200)
            read = [text for text in texts()[count - 1:] if text]
            outline = page.evaluate("window.editor.ask('titles')")
            cells_after = page.evaluate("window.editor.ask('cells').length")
            check('a Word file is put in with its title, text, lists and table', done is True and read[:10] == ['Lease', 'The tenant pays the rent.', 'first', 'second', 'dot', 'Month', 'Sum', 'May', '100', 'Total'] and 'عقد إيجار' in read and len(outline) == titles_before + 1 and (outline[-1]['text'], outline[-1]['level']) == ('Lease', 1) and cells_after == cells_before + 5, (done, read, outline[-1:], cells_before, cells_after))
            page.keyboard.press('Control+End')
            page.keyboard.press('Control+Shift+Home')
            again = page.evaluate("""() => {
                const data = new DataTransfer();
                document.querySelector('.ed-input').dispatchEvent(new ClipboardEvent('copy', { clipboardData: data, cancelable: true }));
                return data.getData('text/html');
            }""")
            # The file's own font goes with its text; what is checked here is the rest.
            again = re.sub(r'</?span[^>]*>', '', again)
            again = re.sub(r'<colgroup>.*?</colgroup>', '', again)
            again = re.sub(r'<td([^>]*) style="[^"]*"', r'<td\1', again)
            # So does the room a Word file's paragraphs keep after them.
            again = re.sub(r' data-ed-set="[^"]*"', '', again)
            again = again[again.rfind('Lease</h1>'):]
            check('with its looks, its link, and what its lists count with', '<b>tenant</b>' in again and '<a href="https://example.com/rent">the rent</a>' in again and '<ol><li dir="ltr">first</li><li dir="ltr">second</li></ol><ul><li dir="ltr">dot</li></ul>' in again and '<i>100</i>' in again and 'dir="rtl" style="text-align:center">عقد إيجار' in again and '<td colspan="2">' in again, again[:900])
            # The Word file this editor writes (`cargo xtask docx-test` leaves one) is read too.
            own = os.path.join(ROOT, 'target', 'contract.docx')
            if os.path.exists(own):
                with open(own, 'rb') as file:
                    packed = base64.b64encode(file.read()).decode()
                page.keyboard.press('Control+End')
                page.keyboard.press('Enter')
                count = len(texts())
                titles_before = page.evaluate("window.editor.ask('titles').length")
                done = page.evaluate("""async (packed) => {
                    const bytes = Uint8Array.from(atob(packed), (letter) => letter.charCodeAt(0));
                    return window.editor.bringWord(bytes);
                }""", packed)
                page.wait_for_timeout(200)
                read = [text for text in texts()[count - 1:] if text]
                gained = page.evaluate("window.editor.ask('titles').length") - titles_before
                check('the Word file this editor writes is read back with its title and its text', done is True and read[0] == 'عقد تقديم خدمات' and len(read) > 8 and gained >= 1, (done, read[:4], gained))
                # Its lists come back as lists: of numbers, with letters a level down.
                page.keyboard.press('Control+End')
                page.keyboard.press('Control+Shift+Home')
                copied = page.evaluate("""() => {
                    const data = new DataTransfer();
                    document.querySelector('.ed-input').dispatchEvent(new ClipboardEvent('copy', { clipboardData: data, cancelable: true }));
                    return data.getData('text/html');
                }""")
                shape = re.sub(r' (dir|style|data-ed-set)="[^"]*"', '', copied)
                shape = shape[max(shape.rfind('counted one') - 80, 0):]
                check('and its lists as lists, of the kinds and depths they had', '<ol><li>counted one</li><li>counted two</li><ol type="a" data-list="alpha"><li>lettered</li></ol></ol>' in shape, shape[:400])
                legal = re.sub(r' (dir|style|data-ed-set)="[^"]*"', '', copied)
                check('and its levelled numbers as levelled numbers, a level down too', '<ol data-list="legal"><li>البند الأول</li><ol data-list="legal"><li>فرع من البند الأول</li></ol></ol>' in legal, legal[max(legal.find('البند') - 80, 0):][:300])
                # Opened as a new document, the file also gives its sheet and the foot of its pages,
                # the numbers Word counts as numbers this editor counts.
                opened = page.evaluate("""async (packed) => {
                    const bytes = Uint8Array.from(atob(packed), (letter) => letter.charCodeAt(0));
                    const { read } = await import('/shell/docx.js');
                    const { mount } = await import('/shell/mount.js');
                    const host = document.createElement('div');
                    host.style.cssText = 'position:fixed;left:-3000px;top:0;width:900px;height:700px;overflow:auto';
                    document.body.append(host);
                    const fonts = [{ family: 'amiri', url: '/fixtures/fonts/Amiri-Regular.ttf' }, { family: 'crimson', url: '/fixtures/fonts/CrimsonText-Regular.ttf' }];
                    const { view } = await mount(host, { fonts });
                    const found = await read(bytes);
                    const done = await view.bringWord(bytes, { sheet: true });
                    view.send(new window.wire.Request().layout(3));
                    const foot = window.wire.list(view.engine.page(0)).filter((item) => item.glyphs).length;
                    return { sheet: found.sheet, head: found.head, foot: found.foot, done, pages: view.state.pages, blocks: view.ask('blocks').length, foot_drawn: foot, notes: view.ask('notes').map((note) => note.text), footed: !view.can('set-notes-place', { value: 'foot' }), floating: view.ask('images').filter((image) => image.floats).map(({ wraps, clear, across, down }) => ({ wraps, clear, across, down })) };
                }""", packed)
                a4 = {'page-width': 38080, 'page-height': 53888, 'margin-top': 4608, 'margin-bottom': 4608, 'margin-start': 4608, 'margin-end': 4608, 'page-dir': 'rtl'}
                check('opened as a new document, a Word file gives its sheet and the foot of its pages', opened['sheet'] == a4 and opened['head'] is None and opened['foot'] == {'text': 'صفحة {page} من {pages}', 'align': 'center'} and opened['done'] is True and opened['blocks'] > 8 and opened['pages'] >= 2, opened)
                floating = opened['floating']
                check('and a picture the text goes round only above and under, at its paragraph\'s corner', len(floating) == 1 and floating[0]['wraps'] is True and floating[0]['clear'] is True and abs(floating[0]['across']) <= 64 and floating[0]['down'] == 0, floating)
                check('and its footnotes as notes at the foot of their pages', opened['notes'] == ['Approved by both parties.'] and opened['footed'] is True, (opened['notes'], opened['footed']))
            else:
                print('web-test: no Word file of this editor here (cargo xtask docx-test leaves one), none is read back')
            refused = page.evaluate("window.editor.bringWord(new Blob(['not a Word file']))")
            check('a file that is no Word file puts nothing in', refused is False, refused)
        # A table whose cells lie over others is put in so, and copied so.
        page.keyboard.press('Control+End')
        page.keyboard.press('Enter')
        cells_before = page.evaluate("window.editor.ask('cells').length")
        merged = '<table><tr><td colspan="2">wide</td><td rowspan="2">tall</td></tr><tr><td>m1</td><td>m2</td></tr></table>'
        page.evaluate(paste, [merged, 'words'])
        page.wait_for_timeout(100)
        cells_after = page.evaluate("window.editor.ask('cells').length")
        page.keyboard.press('Control+End')
        page.keyboard.press('Control+Shift+Home')
        copied = page.evaluate("""() => {
            const data = new DataTransfer();
            document.querySelector('.ed-input').dispatchEvent(new ClipboardEvent('copy', { clipboardData: data, cancelable: true }));
            return data.getData('text/html');
        }""")
        copied = re.sub(r' (dir|style)="[^"]*"', '', copied[copied.rfind('<table'):])
        check('a table whose cells lie over others is put in and copied so', cells_after == cells_before + 4 and copied.replace('<table dir="rtl">', '<table>').startswith('<table><tr><td colspan="2"><p>wide</p></td><td rowspan="2"><p>tall</p></td></tr><tr><td><p>m1</p></td><td><p>m2</p></td></tr></table>'), (cells_before, cells_after, copied[:300]))
        # A Word file's paragraphs are set as its styles say: a style, the style it is based on,
        # what the file says of every paragraph — indents, room, lines, tabs, the size of the text.
        import io, zipfile
        W = 'xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"'
        styles = f'''<w:styles {W}><w:docDefaults><w:rPrDefault><w:rPr><w:kern w:val="24"/><w:sz w:val="22"/></w:rPr></w:rPrDefault><w:pPrDefault><w:pPr><w:spacing w:after="160" w:line="259" w:lineRule="auto"/></w:pPr></w:pPrDefault></w:docDefaults>
            <w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/></w:style>
            <w:style w:type="paragraph" w:styleId="Body"><w:name w:val="Body"/><w:basedOn w:val="Normal"/><w:pPr><w:spacing w:after="240" w:line="360" w:lineRule="auto"/><w:ind w:left="720"/><w:tabs><w:tab w:val="left" w:pos="2000"/><w:tab w:val="right" w:leader="dot" w:pos="9000"/></w:tabs></w:pPr><w:rPr><w:sz w:val="28"/><w:b/></w:rPr></w:style>
            <w:style w:type="paragraph" w:styleId="Body2"><w:name w:val="Body 2"/><w:basedOn w:val="Body"/><w:pPr><w:ind w:firstLine="360"/><w:keepNext/><w:tabs><w:tab w:val="clear" w:pos="2000"/></w:tabs></w:pPr></w:style>
            <w:style w:type="character" w:styleId="Loud"><w:name w:val="Loud"/><w:rPr><w:sz w:val="40"/><w:i/></w:rPr></w:style></w:styles>'''
        document = f'''<w:document {W}><w:body>
            <w:p><w:pPr><w:pStyle w:val="Body2"/></w:pPr><w:r><w:t>styled</w:t></w:r><w:r><w:tab/></w:r><w:r><w:rPr><w:rStyle w:val="Loud"/></w:rPr><w:t>loud</w:t></w:r></w:p>
            <w:p><w:pPr><w:spacing w:line="280" w:lineRule="exact"/></w:pPr><w:r><w:t>usual</w:t></w:r></w:p>
            <w:p><w:pPr><w:spacing w:before="100" w:line="300" w:lineRule="atLeast"/><w:ind w:hanging="200"/><w:pageBreakBefore/></w:pPr><w:r><w:t>own</w:t></w:r></w:p>
            <w:p><w:r><w:t>before a break</w:t></w:r><w:r><w:br w:type="page"/></w:r></w:p>
            <w:p><w:r><w:rPr><w:caps/></w:rPr><w:t>shout</w:t></w:r></w:p>
            <w:tbl><w:tblGrid><w:gridCol w:w="2000"/><w:gridCol w:w="3000"/></w:tblGrid>
              <w:tr><w:trPr><w:cantSplit/><w:trHeight w:val="600"/><w:tblHeader/></w:trPr><w:tc><w:tcPr><w:shd w:val="clear" w:fill="FFEE00"/></w:tcPr><w:p><w:r><w:t>h1</w:t></w:r></w:p></w:tc><w:tc><w:tcPr><w:vAlign w:val="center"/></w:tcPr><w:p><w:r><w:t>h2</w:t></w:r></w:p></w:tc></w:tr>
              <w:tr><w:trPr><w:cantSplit/></w:trPr><w:tc><w:p><w:r><w:t>c1</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>c2</w:t></w:r></w:p></w:tc></w:tr></w:tbl>
            <w:p><w:r><w:br w:type="page"/></w:r></w:p><w:p><w:r><w:t>after a lone break</w:t></w:r></w:p>
            <w:p><w:r><w:br w:type="page"/><w:t>led by a break</w:t></w:r></w:p>
            <w:p xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006" xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing" xmlns:wps="http://schemas.microsoft.com/office/word/2010/wordprocessingShape" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:v="urn:schemas-microsoft-com:vml"><w:r><w:t>boxes below</w:t></w:r>
              <w:r><mc:AlternateContent><mc:Choice Requires="wps"><w:drawing><wp:anchor><wp:positionH relativeFrom="column"><wp:posOffset>0</wp:posOffset></wp:positionH><wp:positionV relativeFrom="paragraph"><wp:posOffset>254000</wp:posOffset></wp:positionV><a:graphic><a:graphicData><wps:wsp><wps:txbx><w:txbxContent><w:p><w:r><w:t>lower box</w:t></w:r></w:p></w:txbxContent></wps:txbx></wps:wsp></a:graphicData></a:graphic></wp:anchor></w:drawing></mc:Choice>
                <mc:Fallback><w:pict><v:shape style="position:absolute;margin-top:20pt"><v:textbox><w:txbxContent><w:p><w:r><w:t>lower box</w:t></w:r></w:p></w:txbxContent></v:textbox></v:shape></w:pict></mc:Fallback></mc:AlternateContent></w:r>
              <w:r><w:pict><v:shape style="position:absolute;margin-left:0;margin-top:5pt"><v:textbox><w:txbxContent><w:p><w:r><w:t>upper box</w:t></w:r></w:p></w:txbxContent></v:textbox></v:shape></w:pict></w:r></w:p>
            <w:p><w:r><w:t>noted</w:t></w:r><w:r><w:footnoteReference w:id="2"/></w:r><w:r><w:t xml:space="preserve"> and on</w:t></w:r></w:p>
            <w:sectPr xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><w:headerReference w:type="default" r:id="rIdH"/><w:headerReference w:type="first" r:id="rIdF"/><w:footerReference w:type="default" r:id="rIdT"/><w:titlePg/></w:sectPr>
            </w:body></w:document>'''
        counted_page = '<w:r><w:fldChar w:fldCharType="begin"/></w:r><w:r><w:instrText> PAGE </w:instrText></w:r><w:r><w:fldChar w:fldCharType="separate"/></w:r><w:r><w:t>7</w:t></w:r><w:r><w:fldChar w:fldCharType="end"/></w:r>'
        ends_of_pages = {
            'word/_rels/document.xml.rels': '<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rIdH" Target="header1.xml"/><Relationship Id="rIdF" Target="header2.xml"/><Relationship Id="rIdT" Target="footer1.xml"/></Relationships>',
            'word/header1.xml': f'<w:hdr {W}><w:p><w:r><w:rPr><w:b/></w:rPr><w:t xml:space="preserve">Page </w:t></w:r>{counted_page}</w:p><w:p><w:r><w:t>second line</w:t></w:r></w:p></w:hdr>',
            'word/header2.xml': f'<w:hdr {W}><w:p><w:r><w:t>First only</w:t></w:r></w:p></w:hdr>',
            'word/footnotes.xml': f'<w:footnotes {W}><w:footnote w:type="separator" w:id="0"><w:p><w:r><w:separator/></w:r></w:p></w:footnote><w:footnote w:id="2"><w:p><w:r><w:footnoteRef/></w:r><w:r><w:t xml:space="preserve"> Said in a note,</w:t></w:r></w:p><w:p><w:r><w:t>in two paragraphs &amp; = 100%.</w:t></w:r></w:p></w:footnote></w:footnotes>',
            'word/footer1.xml': f'<w:ftr {W}><w:p><w:r><w:t>of </w:t></w:r><w:fldSimple w:instr=" NUMPAGES "><w:r><w:t>9</w:t></w:r></w:fldSimple></w:p></w:ftr>',
        }
        packed_styles = io.BytesIO()
        with zipfile.ZipFile(packed_styles, 'w', zipfile.ZIP_DEFLATED) as made:
            made.writestr('[Content_Types].xml', '<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"/>')
            made.writestr('word/document.xml', document)
            made.writestr('word/styles.xml', styles)
            for path, part in ends_of_pages.items():
                made.writestr(path, part)
        styled = page.evaluate("""async (packed) => {
            const { mount } = await import('/shell/mount.js');
            const fonts = [{ family: 'amiri', url: '/fixtures/fonts/Amiri-Regular.ttf' }, { family: 'crimson', url: '/fixtures/fonts/CrimsonText-Regular.ttf' }];
            const host = document.createElement('div');
            host.style.cssText = 'position:fixed;left:-3000px;top:0;width:900px;height:700px;overflow:auto';
            document.body.append(host);
            const { view } = await mount(host, { fonts });
            const done = await view.bringWord(Uint8Array.from(atob(packed), (letter) => letter.charCodeAt(0)), { sheet: true });
            const ends = view.ask('ends').map((end) => [end.where, end.first === true, end['skip-first'] === true, end.text]);
            const said = [];
            // The caret one letter into each block in turn: the start of the document, then a line
            // down and to the line's start.
            const press = (...keys) => view.send(keys.reduce((request, key) => request.press(key, false), new window.wire.Request()));
            press(8, 1);
            for (let block = 0; block < 3; block += 1) {
                const look = view.look();
                said.push({ attrs: look.attrs, props: look.props });
                press(7, 4, 1);
            }
            press(8, 1, 1, 1, 1, 1, 1, 1, 1);
            const loud = view.look().props;
            // The block after the break, and the table as it is copied.
            press(8, 7, 7, 7, 7, 4, 1);
            const broken = view.look().attrs;
            view.send(new window.wire.Request().press(8, false).press(9, true));
            const copied = view.engine.picked_html();
            const cells = view.ask('cells');
            for (let turn = 0; turn < 50 && !view.state.complete; turn += 1) {
                view.send(new window.wire.Request().layout(50));
            }
            const placed = view.ask('blocks').map((block) => [block.text, block.page, block.y]);
            return { placed, ends, done, said, loud, broken, table: copied.slice(copied.indexOf('<table')), notes: (view.ask('notes') ?? []).map((note) => [note.number, note.text]), head: cells.filter((cell) => cell.head).length, whole: cells.filter((cell) => cell.whole).length, tall: cells[0]?.['height-said'] ?? null, fill: cells[0]?.fill ?? null, stand: cells[1]?.stand ?? null, texts: view.ask('blocks').map((block) => block.text) };
        }""", base64.b64encode(packed_styles.getvalue()).decode())
        first, second, third = (styled['said'] + [{}, {}, {}])[:3]
        expected_first = {'indent-start': 36 * 64, 'first-line': 18 * 64, 'space-after': 12 * 64, 'line-percent': 150, 'keep-next': True, 'tabs': '28800:e:d', 'text-size': 14 * 64}
        # Kerned from 12 points on: the larger text of the first paragraph is, the others' is not.
        expected_second = {'space-after': 8 * 64, 'line-exact': 14 * 64, 'text-size': 11 * 64, 'no-kern': True}
        expected_third = {'space-before': 5 * 64, 'space-after': 8 * 64, 'line-least': 15 * 64, 'hanging': 10 * 64, 'page-break-before': True, 'text-size': 11 * 64, 'no-kern': True}
        check('a Word file\'s paragraphs are set as its styles say, kerned where it asks', styled['done'] is True and styled['texts'][:3] == ['styled\tloud', 'usual', 'own'] and first.get('attrs') == expected_first and first.get('props', {}).get('bold') is True and second.get('attrs') == expected_second and third.get('attrs') == expected_third and styled['loud'].get('size') == 20 * 64 and styled['loud'].get('italic') is True and styled['loud'].get('bold') is True, styled)
        check('and a note of the file is a note here, with its words', styled['notes'] == [[1, 'Said in a note, in two paragraphs & = 100%.']] and any(text == 'noted\ufffc and on' for text in styled['texts']), (styled['notes'], styled['texts'][-4:]))
        check('and what stands at the head and the foot of its pages, the first page\'s own too, with the numbers it counts', styled['ends'] == [['head', False, False, 'Page {page}\nsecond line'], ['head', True, False, 'First only'], ['foot', False, True, 'of {pages}']], styled['ends'])
        table_said = re.sub(r'</?span[^>]*>| dir="ltr"| data-ed-set="[^"]*"', '', styled.get('table', ''))
        check('and its page breaks, its capitals, and what its tables say of their cells, columns and rows', styled['texts'][3:9] == ['before a break', 'SHOUT', 'h1', 'h2', 'c1', 'c2'] and styled['broken'].get('page-break-before') is True and table_said.replace('<table dir="rtl">', '<table>').startswith('<table><colgroup><col style="width:100pt"><col style="width:150pt"></colgroup><tr><td style="background-color:#ffee00;"><p>h1</p></td><td style="vertical-align:middle;"><p>h2</p></td></tr>') and styled.get('head') == 2 and styled.get('whole') == 4 and styled.get('tall') == 30 * 64 and styled.get('fill') == 0xFFEE00FF and styled.get('stand') == 'middle', (styled['texts'], styled['broken'], table_said, styled.get('head'), styled.get('whole'), styled.get('tall'), styled.get('fill'), styled.get('stand')))
        broken_placed = styled.get('placed', [])
        broken_texts = [text for text, *_ in broken_placed]
        start_of = lambda text: next(([page, y] for said, page, y in broken_placed if said == text), None)
        top_of = lambda page: min(y for _, at, y in broken_placed if at == page)
        lone, led = start_of('after a lone break'), start_of('led by a break')
        check('a paragraph of a page break alone leaves no empty line: the next paragraph starts the next page, and text after a break at the start of its paragraph starts one too',
              'c2' in broken_texts and broken_texts[broken_texts.index('c2') + 1:broken_texts.index('c2') + 3] == ['after a lone break', 'led by a break'] and lone and led
              and lone[0] == start_of('c2')[0] + 1 and lone[1] == top_of(lone[0]) and led[0] == lone[0] + 1 and led[1] == top_of(led[0]), broken_placed)
        boxed_at = broken_texts.index('boxes below') if 'boxes below' in broken_texts else -1
        check("the words of a Word file's text boxes come in after the paragraph they are drawn in, once each, the higher box first",
              boxed_at >= 0 and broken_texts[boxed_at:boxed_at + 3] == ['boxes below', 'upper box', 'lower box'] and broken_texts.count('lower box') == 1, broken_texts)
        # A saved version is shown on a page of its own, to be looked at and not written in, and how
        # it differs from another is shown there: two earlier versions compared.
        versions = page.evaluate("""async () => {
            const { mount } = await import('/shell/mount.js');
            const fonts = [{ family: 'amiri', url: '/fixtures/fonts/Amiri-Regular.ttf' }, { family: 'crimson', url: '/fixtures/fonts/CrimsonText-Regular.ttf' }];
            const start = async (options) => {
                const host = document.createElement('div');
                host.style.cssText = 'position:fixed;left:-3000px;top:0;width:900px;height:700px;overflow:auto';
                document.body.append(host);
                return (await mount(host, { fonts, ...options })).view;
            };
            // Two versions made here: one says more than the other.
            const first = await start({});
            first.run('insert-text', { text: 'The price is fixed.' });
            const older = first.engine.snapshot();
            first.run('insert-text', { text: ' It is paid monthly.' });
            const newer = first.engine.snapshot();
            const shown = await start({ snapshot: newer, seat: 'reader' });
            const texts = (view) => view.ask('blocks').map((block) => block.text);
            const refused = shown.run('insert-text', { text: 'no' });
            const differs = shown.compare(older);
            return { read: texts(shown), refused: Boolean(refused.refused) || !refused.changed, still: texts(shown), differs };
        }""")
        wrote = [found for found in (versions['differs'] or []) if found.get('what') == 'inserted']
        check('a saved version is shown to be read, and how it differs from an earlier one', versions['read'] == ['The price is fixed. It is paid monthly.'] and versions['refused'] and versions['still'] == versions['read'] and len(wrote) == 1 and wrote[0].get('text') == ' It is paid monthly.', versions)
        # A version read against an earlier one: what was taken out since stands in the text again,
        # with a red line through it, and is told where it stands; the page is not written in.
        against = page.evaluate("""async () => {
            const { mount } = await import('/shell/mount.js');
            const fonts = [{ family: 'amiri', url: '/fixtures/fonts/Amiri-Regular.ttf' }, { family: 'crimson', url: '/fixtures/fonts/CrimsonText-Regular.ttf' }];
            const start = async (options) => {
                const host = document.createElement('div');
                host.style.cssText = 'position:fixed;left:0;top:0;width:900px;height:700px;overflow:auto;opacity:0.01';
                document.body.append(host);
                return { host, view: (await mount(host, { fonts, ...options })).view };
            };
            const first = (await start({})).view;
            first.run('insert-text', { text: 'The price is fixed and final.' });
            const older = first.engine.snapshot();
            for (let times = 0; times < 11; times += 1) {
                first.run('delete-backward');
            }
            first.run('insert-text', { text: '.' });
            const newer = first.engine.snapshot();
            const { host, view } = await start({ snapshot: newer, against: older });
            await new Promise((done) => setTimeout(done, 200));
            const texts = (shown) => shown.ask('blocks').map((block) => block.text);
            const refused = view.run('insert-text', { text: 'no' });
            // Red on the page's own canvases: the line through what went.
            let red = 0;
            for (const canvas of host.querySelectorAll('canvas')) {
                const data = canvas.getContext('2d').getImageData(0, 0, canvas.width, canvas.height).data;
                for (let at = 0; at < data.length; at += 4) {
                    if (data[at] > 200 && data[at + 1] < 90 && data[at + 2] < 90 && data[at + 3] > 200) red += 1;
                }
            }
            return { now: texts(first), read: texts(view), refused: Boolean(refused.refused) || !refused.changed, differs: view.differences(), alone: first.differences(), red };
        }""")
        went = [found for found in against['differs'] if found.get('what') == 'deleted']
        check('a version read against an earlier one shows what was taken out struck where it was', against['now'] == ['The price is fixed.'] and against['read'] == ['The price is fixed. and final.'] and against['refused'] and len(went) == 1 and went[0].get('text') == ' and final.' and went[0].get('x', 0) > 0 and against['alone'] == [] and against['red'] > 20, against)
        # A row of cells copied and pasted in the row under it: its cells are written into those
        # cells, and no table is made.
        page.keyboard.press('Control+End')
        page.keyboard.press('Enter')
        page.evaluate("window.editor.run('insert-table', { rows: 2, cols: 2 })")
        page.keyboard.type('p')
        page.keyboard.press('Tab')
        page.keyboard.type('q')
        cells_before = page.evaluate("window.editor.ask('cells').length")
        page.evaluate("window.editor.run('pick-row')")
        row = page.evaluate("""() => {
            const data = new DataTransfer();
            document.querySelector('.ed-input').dispatchEvent(new ClipboardEvent('copy', { clipboardData: data, cancelable: true }));
            return data.getData('text/html');
        }""")
        page.keyboard.press('ArrowRight')
        page.keyboard.press('Tab')
        count = len(texts())
        page.evaluate(paste, [row, 'p q'])
        page.wait_for_timeout(100)
        after = texts()
        filled = [text for text in after[-6:] if text]
        check('cells copied are written into the cells they are pasted on', row.replace('<table dir="rtl">', '<table>').startswith('<table><tr><td>') and len(after) == count and page.evaluate("window.editor.ask('cells').length") == cells_before and filled[-4:] == ['p', 'q', 'p', 'q'], (row[:80], count, len(after), filled))
        # A field copied is a field where it is pasted: the same in all but its name.
        page.keyboard.press('Control+End')
        page.keyboard.press('Enter')
        page.evaluate("window.editor.run('insert-field', { id: 'carry', name: 'Carried & kept', type: 'text', party: 'buyer', required: true })")
        page.keyboard.press('Shift+ArrowLeft')
        one = page.evaluate("""() => {
            const data = new DataTransfer();
            document.querySelector('.ed-input').dispatchEvent(new ClipboardEvent('copy', { clipboardData: data, cancelable: true }));
            return data.getData('text/html');
        }""")
        page.keyboard.press('ArrowRight')
        page.evaluate(paste, [one, 'Carried & kept'])
        page.wait_for_timeout(100)
        twins = page.evaluate("window.editor.ask('fields').filter((field) => field.name === 'Carried & kept')")
        check('a field copied and pasted is a field again, with a name of its own', 'data-ed-object="insert-field?' in one and len(twins) == 2 and twins[0]['id'] != twins[1]['id'] and all(twin.get('party') == 'buyer' and twin.get('required') is True and twin.get('type') == 'text' for twin in twins), (one, twins))
        # A clause copied is a clause where it is pasted, with a name of its own.
        page.keyboard.press('Control+End')
        page.keyboard.press('Enter')
        page.keyboard.press('Enter')
        page.keyboard.press('ArrowUp')
        page.evaluate("window.editor.run('insert-clause', { id: 'carry-c', optional: true, group: 'carried' })")
        page.keyboard.type('Carried clause')
        page.keyboard.press('ArrowDown')
        page.keyboard.type('its body')
        page.keyboard.press('Shift+Home')
        page.keyboard.press('Shift+ArrowUp')
        clause_html = page.evaluate("""() => {
            const data = new DataTransfer();
            document.querySelector('.ed-input').dispatchEvent(new ClipboardEvent('copy', { clipboardData: data, cancelable: true }));
            return data.getData('text/html');
        }""")
        page.keyboard.press('Control+End')
        page.evaluate(paste, [clause_html, 'Carried clause its body'])
        page.wait_for_timeout(100)
        pair = page.evaluate("window.editor.ask('clauses').filter((clause) => clause.title === 'Carried clause')")
        check('a clause copied and pasted is a clause again, with a name of its own', clause_html.count('data-ed-block="clause?') == 2 and len(pair) == 2 and pair[0]['id'] != pair[1]['id'] and all(one.get('text') == 'its body' and one.get('optional') is True and one.get('group') == 'carried' for one in pair), (clause_html, pair))
        # Another wording takes the place of a clause's, with its looks and its list.
        swapped = page.evaluate("""() => {
            const done = window.editor.putClauseWording('<p>New <b>bold</b> wording</p><ul><li>first</li><li>second</li></ul>', { id: 'carry-c', title: 'Swapped', variant: 'v2' });
            const none = window.editor.putClauseWording('<p>x</p>', { id: 'no-such-clause' });
            const clause = window.editor.ask('clauses').find((found) => found.id === 'carry-c');
            // The body read back with its looks, and put in again as it was read: the same words.
            const read = window.editor.clauseHtml('carry-c');
            const again = window.editor.putClauseWording(read, { id: 'carry-c' });
            const after = window.editor.ask('clauses').find((found) => found.id === 'carry-c');
            return { done, none, title: clause.title, text: clause.text, variant: clause.variant, group: clause.group,
                read: [/<b>bold<\\/b>/.test(read), (read.match(/<li/g) ?? []).length, window.editor.clauseHtml('no-such-clause')], again, same: after.text === clause.text };
        }""")
        check('another wording with its looks takes the place of a clause\'s, and the body is read back with them',
              swapped == {'done': True, 'none': False, 'title': 'Swapped', 'text': 'New bold wording\nfirst\nsecond', 'variant': 'v2', 'group': 'carried',
                          'read': [True, 2, None], 'again': True, 'same': True}, swapped)
        # A quote: made by its key, pasted from another program's HTML, and copied as one.
        page.keyboard.press('Control+End')
        page.keyboard.press('Enter')
        page.keyboard.type('quoted by key')
        page.keyboard.press('Control+Shift+B')
        by_key = page.evaluate("window.editor.look().attrs?.quote ?? null")
        page.keyboard.press('Enter')
        page.keyboard.press('Enter')
        page.evaluate(paste, ['<blockquote><p>pasted one</p><p>pasted two</p></blockquote><p>plain end</p>', 'pasted one pasted two plain end'])
        page.wait_for_timeout(100)
        page.keyboard.press('Shift+Control+Home')
        quotes = page.evaluate("""() => {
            const data = new DataTransfer();
            document.querySelector('.ed-input').dispatchEvent(new ClipboardEvent('copy', { clipboardData: data, cancelable: true }));
            return data.getData('text/html');
        }""")
        quotes = re.sub(r' (dir|style|data-ed-block)="[^"]*"', '', quotes)
        page.keyboard.press('Control+End')
        check('a quote is made by its key, pasted and copied as a quote', by_key is True and quotes.endswith('<blockquote><p>quoted by key</p><p>pasted one</p><p>pasted two</p></blockquote><p>plain end</p>'), (by_key, quotes[-300:]))
        # Code: made by its key where text is picked, and read from another program's HTML.
        page.keyboard.press('Control+End')
        page.keyboard.press('Enter')
        page.keyboard.type('run this')
        page.keyboard.press('Shift+Home')
        page.keyboard.press('Control+e')
        coded = page.evaluate("window.editor.look().props.code ?? null")
        page.keyboard.press('Control+e')
        uncoded = page.evaluate("window.editor.look().props.code ?? null")
        page.keyboard.press('End')
        page.evaluate(paste, [' and <code>that</code>', ' and that'])
        page.wait_for_timeout(100)
        page.keyboard.press('ArrowLeft')
        pasted_code = page.evaluate("window.editor.look().props.code ?? null")
        page.keyboard.press('Control+End')
        check('text is made code by its key and read as code from HTML', (coded, uncoded, pasted_code) == (True, None, True), (coded, uncoded, pasted_code))
        # A table copied keeps how wide its columns say they are, also read from another program's HTML.
        page.keyboard.press('Control+End')
        page.keyboard.press('Enter')
        page.evaluate("window.editor.run('insert-table', { rows: 1, cols: 2 })")
        page.keyboard.type('w')
        page.evaluate("window.editor.run('set-column-width', { width: 60 * 64 })")
        page.evaluate("window.editor.run('pick-row')")
        wide_html = page.evaluate("""() => {
            const data = new DataTransfer();
            document.querySelector('.ed-input').dispatchEvent(new ClipboardEvent('copy', { clipboardData: data, cancelable: true }));
            return data.getData('text/html');
        }""")
        tables_before = max(cell['table'] for cell in page.evaluate("window.editor.ask('cells')"))
        page.keyboard.press('Control+End')
        page.evaluate(paste, [wide_html, 'w'])
        page.evaluate(paste, ['<table><col width="80"><col style="width:45pt"><tr><td>m</td><td>n</td></tr></table>', 'm n'])
        page.wait_for_timeout(100)
        widths = page.evaluate("(after) => window.editor.ask('cells').filter((cell) => cell.table > after).map((cell) => cell['width-said'] ?? null)", tables_before)
        check('the columns of a table pasted are as wide as they said', '<colgroup><col style="width:60pt"><col></colgroup>' in wide_html and widths == [60 * 64, None, 60 * 64, 45 * 64], (wide_html, widths))
        # A page of its own: words in grey say what to write while the document is empty; the page
        # lets its user write or only read; a toolbar asks whether a command would do anything; the
        # pages are shown as wide as the window.
        own = page.evaluate("""async () => {
            const { mount } = await import('/shell/mount.js');
            const fonts = [{ family: 'amiri', url: '/fixtures/fonts/Amiri-Regular.ttf' }, { family: 'crimson', url: '/fixtures/fonts/CrimsonText-Regular.ttf' }];
            const host = document.createElement('div');
            host.style.cssText = 'position:fixed;left:0;top:0;width:500px;height:400px;overflow:auto;opacity:0.01';
            document.body.append(host);
            const { view } = await mount(host, { fonts, placeholder: 'Write the contract here' });
            const grey = () => {
                const canvas = view.shown.get(0).main;
                const data = canvas.getContext('2d').getImageData(0, 0, canvas.width, canvas.height).data;
                let count = 0;
                for (let at = 0; at < data.length; at += 4) {
                    if (Math.abs(data[at] - 173) < 12 && Math.abs(data[at + 1] - 181) < 12 && Math.abs(data[at + 2] - 189) < 12) count += 1;
                }
                return count;
            };
            const texts = () => view.ask('blocks').map((block) => block.text);
            const hinted = grey();
            const could = [view.can('toggle-bold'), view.can('pick-row'), view.can('no-such-command')];
            view.run('insert-text', { text: 'x' });
            const written = grey();
            view.setEditable(false);
            view.run('insert-text', { text: 'y' });
            const read = [texts(), view.can('insert-text', { text: 'q' })];
            view.setEditable(true);
            view.run('insert-text', { text: 'z' });
            const again = texts();
            view.fitWidth();
            const fitted = [view.pageWidth, host.clientWidth - 2 * view.gap];
            host.remove();
            return { hinted, written, could, read, again, fitted };
        }""")
        check('words in grey say what to write while the document is empty', own['hinted'] > 200 and own['written'] < 30, (own['hinted'], own['written']))
        check('a toolbar is told whether a command would do anything', own['could'] == [True, False, False], own['could'])
        check('a page lets its user write or only read', own['read'] == [['x'], False] and own['again'] == ['xz'], (own['read'], own['again']))
        check('the pages are shown as wide as the window', abs(own['fitted'][0] - own['fitted'][1]) < 2, own['fitted'])
        # With the shift key the words alone go in.
        page.keyboard.press('Control+End')
        page.evaluate("document.querySelector('.ed-input').dispatchEvent(new KeyboardEvent('keydown', { key: 'V', ctrlKey: true, shiftKey: true, bubbles: true, cancelable: true }))")
        page.evaluate(paste, [html, 'words only'])
        page.wait_for_timeout(100)
        check('with the shift key what is pasted is the words alone', texts()[-1].endswith('words only'), texts()[-3:])
        check('the browser reported no errors', not errors, errors)
        if not chromium:
            # A telephone as this engine has it: the document is laid out to be read, a finger's tap
            # puts the caret and brings the keyboard's field, what is typed goes in, and the printed
            # pages are a call away.
            phone = browser.new_context(**p.devices['iPhone 14'])
            small = phone.new_page()
            faults = []
            small.on('pageerror', lambda e: faults.append(str(e)))
            small.goto(url.replace('index.html', 'plain.html?reading=auto'))
            small.wait_for_function('window.editor !== undefined')
            small.evaluate("""() => {
                for (let n = 0; n < 30; n += 1) {
                    window.editor.run('insert-text', { text: `سطر ${n} من نص طويل line ${n}` });
                    window.editor.run('split-block');
                }
                document.getElementById('host').scrollTop = 0;
                document.activeElement.blur();
            }""")
            small.wait_for_timeout(300)
            box = small.evaluate("(() => { const b = document.querySelector('.ed-page').getBoundingClientRect(); return [b.left, b.top, b.width, innerWidth]; })()")
            start = small.evaluate('window.editor.state.caret')
            small.touchscreen.tap(box[0] + 100, box[1] + 150)
            small.wait_for_timeout(300)
            tapped = small.evaluate('[window.editor.state.caret, window.editor.focused, window.editor.reading]')
            small.keyboard.type('X')
            typed = [text for text in small.evaluate("window.editor.ask('blocks').map((block) => block.text)") if 'X' in text]
            check('on a telephone of this engine the document is laid out to be read, a tap puts the caret and typing goes in', tapped[2] is True and abs(box[2] - box[3]) < 2 and tapped[0] != start and tapped[1] and len(typed) == 1, (box, start, tapped, typed))
            small.evaluate('window.editor.setReading(false)')
            small.wait_for_timeout(200)
            printed = small.evaluate("[document.querySelector('.ed-page').getBoundingClientRect().width, window.editor.reading]")
            check('and the printed pages are a call away', printed[0] > 700 and printed[1] is False and not faults, (printed, faults))
            bar_checks(browser, url)
            look_checks(browser, url)
            narrow_bar_checks(browser, url)
            more_bar_checks(browser, url)
            table_bar_checks(browser, url)
            field_name_checks(browser, url)
            menu_checks(browser, url)
            put_checks(browser, url)
            regular_title_checks(browser, url)
            one_cell_checks(browser, url)
            sheet_checks(browser, url)
            review_checks(browser, url)
            sections_checks(browser, url)
            word_contents_and_ends_checks(browser, url)
            synth_checks(browser, url)
            list_checks(browser, url)
            small_checks(browser, url)
            find_checks(browser, url)
            said_checks(browser, url)
            object_hands(browser, url)
            last_page_drag(browser, url)
            picture_checks(browser, url)
            ruler_checks(browser, url)
            spell_checks(browser, url)
            app_checks(browser, url)
            fold_checks(browser, url)
            clause_table_checks(browser, url)
            # Fingers that hold and draw are driven through Chromium's own tools: tried there only.
            browser.close()
            print(f"web-test: {checks} checks passed in {'Firefox' if asked == 'firefox' else 'WebKit'} {browser.version}")
            return
        # On a telephone: the editor alone on its page, a finger's tap puts the caret and brings the
        # keyboard's field, and a finger's stroke scrolls without picking text.
        phone = browser.new_context(viewport={'width': 400, 'height': 700}, has_touch=True, is_mobile=True, device_scale_factor=2, permissions=['clipboard-read', 'clipboard-write'])
        small = phone.new_page()
        small.goto(url.replace('index.html', 'plain.html?zoom=0.45'))
        small.wait_for_function('window.editor !== undefined')
        small.evaluate("""() => {
            for (let n = 0; n < 60; n += 1) {
                window.editor.run('insert-text', { text: `line ${n} of a long text to scroll` });
                window.editor.run('split-block');
            }
            document.getElementById('host').scrollTop = 0;
            document.activeElement.blur();
        }""")
        small.wait_for_timeout(200)
        sheet = small.evaluate("(() => { const box = document.querySelector('.ed-page').getBoundingClientRect(); return [box.left, box.top]; })()")
        start = small.evaluate('window.editor.state.caret')
        small.touchscreen.tap(sheet[0] + 120, sheet[1] + 200)
        small.wait_for_timeout(200)
        tapped = small.evaluate('[window.editor.state.caret, window.editor.focused]')
        check('a tap puts the caret and takes the keyboard', tapped[0] != start and tapped[0]['page'] == 0 and tapped[1] is True, (start, tapped))
        finger = phone.new_cdp_session(small)
        finger.send('Input.dispatchTouchEvent', {'type': 'touchStart', 'touchPoints': [{'x': 200, 'y': 500}]})
        for y in range(480, 200, -20):
            finger.send('Input.dispatchTouchEvent', {'type': 'touchMove', 'touchPoints': [{'x': 200, 'y': y}]})
        finger.send('Input.dispatchTouchEvent', {'type': 'touchEnd', 'touchPoints': []})
        small.wait_for_timeout(500)
        stroked = small.evaluate("[document.getElementById('host').scrollTop, window.editor.engine.picked_text()]")
        check("a finger's stroke scrolls and picks nothing", stroked[0] > 100 and stroked[1] == '', stroked)
        # A finger held in place picks the word under it; lifted at once, it picks nothing.
        small.evaluate("document.getElementById('host').scrollTop = 0")
        small.wait_for_timeout(100)
        word_at = small.evaluate("""() => {
            const { caret } = window.editor.send(new window.wire.Request().press(window.wire.MOTION.docStart, false));
            const k = window.editor.scale / 64;
            const box = document.querySelector('.ed-page[data-page="0"]').getBoundingClientRect();
            return [box.left + caret.x * k + 4, box.top + (caret.y + caret.height / 2) * k];
        }""")
        point = [{'x': word_at[0], 'y': word_at[1]}]
        finger.send('Input.dispatchTouchEvent', {'type': 'touchStart', 'touchPoints': point})
        finger.send('Input.dispatchTouchEvent', {'type': 'touchEnd', 'touchPoints': []})
        small.wait_for_timeout(700)
        quick = small.evaluate('window.editor.engine.picked_text()')
        finger.send('Input.dispatchTouchEvent', {'type': 'touchStart', 'touchPoints': point})
        small.wait_for_timeout(700)
        finger.send('Input.dispatchTouchEvent', {'type': 'touchEnd', 'touchPoints': []})
        held = small.evaluate('window.editor.engine.picked_text()')
        check('a finger held in place picks the word under it', quick == '' and held == 'line', (quick, held))
        # What a finger picked has a handle at each end, hanging under the line and away from the
        # other; a finger takes hold of one and draws that end to another place.
        knobs = """() => [...document.querySelectorAll('.ed-handle')].map((handle) => {
            const box = handle.getBoundingClientRect();
            const left = handle.classList.contains('ed-left');
            return { end: handle.dataset.end, left, x: left ? box.right - 17 : box.left + 17, y: box.top + 11, tip: left ? box.right - 6 : box.left + 6, top: box.top };
        })"""
        ends = small.evaluate(knobs)
        by = lambda found, end: next(knob for knob in found if knob['end'] == end)
        check('what a finger picked has a handle under each of its ends', len(ends) == 2 and by(ends, 'kept')['left'] and not by(ends, 'moving')['left'] and by(ends, 'kept')['tip'] < by(ends, 'moving')['tip'] and abs(by(ends, 'kept')['top'] - by(ends, 'moving')['top']) < 1 and by(ends, 'kept')['top'] > word_at[1], ends)

        def draw(knob, dx, dy):
            finger.send('Input.dispatchTouchEvent', {'type': 'touchStart', 'touchPoints': [{'x': knob['x'], 'y': knob['y']}]})
            for step in range(1, 6):
                finger.send('Input.dispatchTouchEvent', {'type': 'touchMove', 'touchPoints': [{'x': knob['x'] + dx * step / 5, 'y': knob['y'] + dy * step / 5}]})
            finger.send('Input.dispatchTouchEvent', {'type': 'touchEnd', 'touchPoints': []})
            small.wait_for_timeout(100)
            return small.evaluate('window.editor.engine.picked_text()')

        line = small.evaluate('window.editor.state.caret.height * window.editor.scale / 64')
        scrolled = small.evaluate("document.getElementById('host').scrollTop")
        longer = draw(by(ends, 'moving'), 60, line * 2)
        after = small.evaluate(knobs)
        check('a finger draws the far end of what is picked to another line', longer.startswith('line 0 of a long text to scroll\nline 1') and longer.count('\n') == 2 and by(after, 'moving')['top'] > by(after, 'kept')['top'] + line and small.evaluate("document.getElementById('host').scrollTop") == scrolled, (longer, after))
        # The near end is taken hold of the same way: from then on it is the end that moves.
        shorter = draw(by(after, 'kept'), 30, 0)
        turned = small.evaluate(knobs)
        check('a finger draws the near end too, and what was picked stays picked from the other', shorter != longer and longer.endswith(shorter) and len(shorter) > 20 and len(turned) == 2, (shorter, longer, turned))
        # Beside what a finger picked stands a menu: copy, cut, paste, pick everything. Copy puts the
        # picked words on the clipboard and leaves them picked; cut takes them out; paste puts them back.
        menu = small.evaluate("[...document.querySelectorAll('.ed-menu button')].map((button) => button.dataset.does)")
        was = small.evaluate('window.editor.engine.picked_text()')
        press = lambda does: small.evaluate(f"(() => {{ const b = document.querySelector('.ed-menu button[data-does=\"{does}\"]'); const box = b.getBoundingClientRect(); return [box.left + box.width / 2, box.top + box.height / 2]; }})()")
        spot = press('copy')
        small.touchscreen.tap(spot[0], spot[1])
        small.wait_for_timeout(200)
        copied = small.evaluate('navigator.clipboard.readText()')
        still = small.evaluate('window.editor.engine.picked_text()')
        check('beside what a finger picked stands a menu, and copy puts the words on the clipboard', menu == ['copy', 'cut', 'paste', 'all'] and copied == was and still == was and len(was) > 20, (menu, copied[:40], still[:40]))
        length = small.evaluate("window.editor.ask('blocks').map((b) => b.text).join('|').length")
        spot = press('cut')
        small.touchscreen.tap(spot[0], spot[1])
        small.wait_for_timeout(200)
        cut = small.evaluate("[window.editor.ask('blocks').map((b) => b.text).join('|').length, window.editor.engine.picked_text(), document.querySelectorAll('.ed-menu').length]")
        small.evaluate("navigator.clipboard.readText().then((text) => window.editor.insert(text))")
        small.wait_for_timeout(200)
        back = small.evaluate("window.editor.ask('blocks').map((b) => b.text).join('|').length")
        check('cut takes the words out and the menu goes; pasted, they are back', cut[0] < length and cut[1] == '' and cut[2] == 0 and back == length, (length, cut, back))
        # An application that draws the finger's menu itself is told where the picked text's first line is, then of none; the editor draws none.
        small.evaluate("window.toldTouch = []; window.editor.onTouchMenu = (info) => window.toldTouch.push(info); window.editor.deselect?.(); window.editor.send(new window.wire.Request().press(window.wire.MOTION.docStart, false))")
        finger.send('Input.dispatchTouchEvent', {'type': 'touchStart', 'touchPoints': point})
        small.wait_for_timeout(700)
        finger.send('Input.dispatchTouchEvent', {'type': 'touchEnd', 'touchPoints': []})
        told = small.evaluate("[window.toldTouch.filter(Boolean).map((one) => [one.page, one.height > 0]), document.querySelectorAll('.ed-menu').length]")
        small.evaluate("window.editor.touchDo('all')")
        picked_all = small.evaluate('window.editor.engine.picked_text().length')
        small.evaluate("window.editor.send(new window.wire.Request().press(window.wire.MOTION.docStart, false))")
        small.wait_for_timeout(100)
        gone = small.evaluate("window.toldTouch.at(-1)")
        small.evaluate("window.editor.onTouchMenu = null")
        check("an application that draws the finger's menu is told where the picked text stands and of none after, and touchDo runs its entries", len(told[0]) >= 1 and told[0][0] == [0, True] and told[1] == 0 and picked_all > 100 and gone is None, (told, picked_all, gone))
        small.keyboard.press('Control+z')
        small.keyboard.press('Control+z')
        finger.send('Input.dispatchTouchEvent', {'type': 'touchStart', 'touchPoints': point})
        small.wait_for_timeout(700)
        finger.send('Input.dispatchTouchEvent', {'type': 'touchEnd', 'touchPoints': []})
        ends = small.evaluate(knobs)
        longer = draw(by(ends, 'moving'), 60, line * 2)
        after = small.evaluate(knobs)
        shorter = draw(by(after, 'kept'), 30, 0)
        turned = small.evaluate(knobs)
        # A handle drawn across the other end and on: nothing is picked for a moment, the finger keeps
        # its hold, and what lies on the other side is picked.
        crossing = by(turned, 'moving')
        across = [by(turned, 'kept')['tip'] - crossing['tip'], by(turned, 'kept')['top'] - crossing['top']]
        further = 40 if across[0] > 0 else -40
        finger.send('Input.dispatchTouchEvent', {'type': 'touchStart', 'touchPoints': [{'x': crossing['x'], 'y': crossing['y']}]})
        finger.send('Input.dispatchTouchEvent', {'type': 'touchMove', 'touchPoints': [{'x': crossing['x'] + across[0], 'y': crossing['y'] + across[1]}]})
        met = small.evaluate("[window.editor.engine.picked_text(), document.querySelectorAll('.ed-handle').length]")
        finger.send('Input.dispatchTouchEvent', {'type': 'touchMove', 'touchPoints': [{'x': crossing['x'] + across[0] + further, 'y': crossing['y'] + across[1]}]})
        finger.send('Input.dispatchTouchEvent', {'type': 'touchEnd', 'touchPoints': []})
        small.wait_for_timeout(100)
        crossed = small.evaluate('window.editor.engine.picked_text()')
        check('a handle drawn across the other end picks what lies on the other side', met == ['', 2] and crossed != '' and crossed != shorter and len(small.evaluate(knobs)) == 2, (met, crossed, shorter))
        # A stroke that scrolls leaves what is picked as it is, with its handles.
        finger.send('Input.dispatchTouchEvent', {'type': 'touchStart', 'touchPoints': [{'x': 200, 'y': 600}]})
        for y in range(580, 300, -20):
            finger.send('Input.dispatchTouchEvent', {'type': 'touchMove', 'touchPoints': [{'x': 200, 'y': y}]})
        finger.send('Input.dispatchTouchEvent', {'type': 'touchEnd', 'touchPoints': []})
        small.wait_for_timeout(500)
        kept = small.evaluate("[document.getElementById('host').scrollTop, window.editor.engine.picked_text(), document.querySelectorAll('.ed-handle').length]")
        check('a stroke that scrolls leaves what is picked as it is', kept[0] > 100 and kept[1] == crossed and kept[2] == 2, kept)
        small.evaluate("document.getElementById('host').scrollTop = 0")
        small.wait_for_timeout(100)
        # A handle held at the window's lower edge: the window scrolls under the finger while it is
        # held, the end following, and stands still once the finger lifts.
        low = by(small.evaluate(knobs), 'moving')
        finger.send('Input.dispatchTouchEvent', {'type': 'touchStart', 'touchPoints': [{'x': low['x'], 'y': low['y']}]})
        finger.send('Input.dispatchTouchEvent', {'type': 'touchMove', 'touchPoints': [{'x': low['x'], 'y': 400}]})
        small.wait_for_timeout(300)
        calm = small.evaluate("[document.getElementById('host').scrollTop, window.editor.engine.picked_text().length]")
        finger.send('Input.dispatchTouchEvent', {'type': 'touchMove', 'touchPoints': [{'x': low['x'], 'y': 690}]})
        small.wait_for_timeout(400)
        crept = small.evaluate("[document.getElementById('host').scrollTop, window.editor.engine.picked_text().length]")
        small.wait_for_timeout(400)
        more = small.evaluate("[document.getElementById('host').scrollTop, window.editor.engine.picked_text().length]")
        finger.send('Input.dispatchTouchEvent', {'type': 'touchEnd', 'touchPoints': []})
        small.wait_for_timeout(100)
        rest = small.evaluate("document.getElementById('host').scrollTop")
        small.wait_for_timeout(300)
        stood = small.evaluate("document.getElementById('host').scrollTop")
        check('a handle held at the window\'s edge scrolls it, the end following, until the finger lifts', calm[0] == 0 and crept[0] > 50 and more[0] >= crept[0] and more[1] >= crept[1] > calm[1] and stood == rest, (calm, crept, more, rest, stood))
        small.evaluate("document.getElementById('host').scrollTop = 0")
        small.wait_for_timeout(100)
        small.touchscreen.tap(sheet[0] + 120, sheet[1] + 300)
        small.wait_for_timeout(100)
        gone = small.evaluate("[document.querySelectorAll('.ed-handle').length, window.editor.engine.picked_text()]")
        check('a tap elsewhere puts the caret there and the handles are gone', gone == [0, ''], gone)
        # Two fingers drawn apart show the pages larger; drawn together, smaller again.
        two = lambda gap: [{'x': 200 - gap, 'y': 350, 'id': 1}, {'x': 200 + gap, 'y': 350, 'id': 2}]
        was = small.evaluate('window.editor.zoom')
        finger.send('Input.dispatchTouchEvent', {'type': 'touchStart', 'touchPoints': two(40)})
        for gap in range(50, 90, 10):
            finger.send('Input.dispatchTouchEvent', {'type': 'touchMove', 'touchPoints': two(gap)})
        wide = small.evaluate('window.editor.zoom')
        for gap in range(70, 20, -10):
            finger.send('Input.dispatchTouchEvent', {'type': 'touchMove', 'touchPoints': two(gap)})
        finger.send('Input.dispatchTouchEvent', {'type': 'touchEnd', 'touchPoints': []})
        narrow = small.evaluate('window.editor.zoom')
        check('two fingers show the pages larger and smaller', abs(wide - was * 2) < 0.01 and abs(narrow - was * 0.75) < 0.01 and small.evaluate('window.editor.engine.picked_text()') == '', (was, wide, narrow))
        # On the telephone the document is shown to be read: one column as wide as the window, in
        # letters of their true size; a field that floats on the printed page stands after its paragraph;
        # a tap still puts the caret and typing still writes. The printed pages come back on request.
        small.evaluate("window.editor.setZoom(0.45)")
        small.evaluate("""() => {
            window.editor.send(new window.wire.Request().press(window.wire.MOTION.docStart, false));
            window.editor.run('insert-field', { id: 'floats', name: 'Sign', type: 'signature', width: 100 * 64, height: 30 * 64, x: 300 * 64, y: 20 * 64 });
        }""")
        before = small.evaluate("({ text: window.editor.ask('blocks').map((b) => b.text).join('|'), width: window.editor.sheet.width, field: window.editor.ask('fields').find((f) => f.id === 'floats') })")
        small.evaluate("() => { window.heardChanged = []; window.stopHearing = window.editor.onChange((change) => window.heardChanged.push(change.docChanged)); }")
        small.evaluate("window.editor.setReading(true)")
        small.wait_for_timeout(200)
        read = small.evaluate("({ text: window.editor.ask('blocks').map((b) => b.text).join('|'), width: window.editor.sheet.width, zoom: window.editor.zoom, page: document.querySelector('.ed-page').getBoundingClientRect().width, field: window.editor.ask('fields').find((f) => f.id === 'floats'), block: window.editor.ask('blocks')[0].frames[0], reading: window.editor.reading })")
        check('to be read, the document is one column as wide as the window in letters of true size', read['reading'] is True and abs(read['page'] - 400) < 3 and read['zoom'] == 1 and abs(read['width'] - 300) <= 1 and read['text'] == before['text'], read)
        check('a field that floats on the printed page stands inside the column', before['field']['x'] > 300 * 64 and 0 <= read['field']['x'] and read['field']['x'] + read['field']['width'] <= read['width'] * 64, (before['field'], read['field']))
        check('and stands after the words of its paragraph, though it is at its start', read['field']['y'] >= read['block']['y'] + 10 * 64 and read['field']['y'] + read['field']['height'] <= read['block']['y'] + read['block']['height'] + 64, (read['field'], read['block']))
        heard = small.evaluate("(() => { window.editor.setReading(false); window.editor.setReading(true); window.stopHearing(); return window.heardChanged; })()")
        check('reading as one column and back changes nothing of the document, as a zoom does not', len(heard) > 0 and True not in heard, heard)
        column = small.evaluate("(() => { const box = document.querySelector('.ed-page').getBoundingClientRect(); return [box.left, box.top]; })()")
        small.touchscreen.tap(column[0] + 200, column[1] + 300)
        small.wait_for_timeout(200)
        small.keyboard.type('READ')
        typed = small.evaluate("window.editor.ask('blocks').map((b) => b.text).join('|')")
        check('a tap puts the caret there and typing writes', 'READ' in typed and len(typed) == len(before['text']) + 4, typed[:200])
        small.evaluate("window.editor.setReading(false)")
        small.wait_for_timeout(200)
        printed = small.evaluate("({ width: window.editor.sheet.width, reading: window.editor.reading, text: window.editor.ask('blocks').map((b) => b.text).join('|'), field: window.editor.ask('fields').find((f) => f.id === 'floats') })")
        check('the printed pages come back on request, with the field floating where it did', printed['reading'] is False and printed['width'] == before['width'] and printed['text'] == typed and printed['field']['x'] == before['field']['x'], (printed, before))
        # Read as one column, a paragraph goes on from one page to the next with no more room between two of its lines there than anywhere.
        seam = browser.new_page(viewport={'width': 400, 'height': 700}, has_touch=True)
        seam.goto(url.replace('index.html', 'plain.html?reading=auto'))
        seam.wait_for_function('window.editor !== undefined')
        steps = seam.evaluate("""async () => {
            const e = window.editor;
            e.run('insert-text', { text: 'word '.repeat(1200) });
            await e.whenComplete();
            e.send(new window.wire.Request().press(window.wire.MOTION.docStart, false));
            const lines = [];
            for (let n = 0; n < 300; n += 1) {
                lines.push([e.state.caret.page, e.spot(e.state.caret).top]);
                if (lines.at(-1)[0] !== lines[0][0]) break;
                e.send(new window.wire.Request().press(window.wire.MOTION.down, false));
            }
            return [e.reading, lines];
        }""")
        rises = [b[1] - a[1] for a, b in zip(steps[1], steps[1][1:])]
        check('read as one column, the lines of a paragraph run on across pages as within one', steps[0] is True and len(rises) > 2 and max(rises) < min(rises) * 2, (steps[0], rises[-4:]))
        seam.close()
        # Switched between the printed pages and the column, or turned on its side, the window shows what it showed: what is picked where it is in view, else the paragraph at its top.
        keep = browser.new_page(viewport={'width': 400, 'height': 700}, has_touch=True)
        keep.goto(url.replace('index.html', 'plain.html'))
        keep.wait_for_function('window.editor !== undefined')
        keep.evaluate("""async () => {
            const e = window.editor;
            for (let n = 0; n < 60; n += 1) e.run('insert-text', { text: `Part ${String(n).padStart(2, '0')} ` + 'of the terms the parties agree to. '.repeat(1 + (n % 9)) }) && e.run('split-block');
            await e.whenComplete();
            e.fitWidth();
            e.send(new window.wire.Request().press(window.wire.MOTION.docStart, false));
            e.host.scrollTop = e.host.scrollHeight * 0.55;
        }""")
        at_top = """(() => { const e = window.editor, k = e.scale / 64;
            return e.ask('blocks').find((b) => b.frames.some((f) => e.top(f.page) + (f.y + f.height) * k > e.host.scrollTop)).text.slice(0, 7); })()"""
        was = keep.evaluate(at_top)
        keep.evaluate("window.editor.setReading(true)")
        read = keep.evaluate(at_top)
        keep.evaluate("window.editor.setReading(false)")
        check('with the caret out of the window, the column and the printed pages show the same paragraph at its top', was not in ('Part 00', None) and read == was == keep.evaluate(at_top), (was, read))
        keep.evaluate("""() => { const e = window.editor, R = window.wire.Request, M = window.wire.MOTION;
            for (let n = 0; n < 40; n += 1) e.send(new R().press(M.blockDown, false));
            e.send(new R().press(M.wordRight, true)); e.send(new R().press(M.wordRight, true));
            e.host.scrollTop -= 200; e.draw(); }""")
        inside = "(() => { const e = window.editor, c = e.state.caret; return [e.pickedText()?.text, Math.round(e.top(c.page) + c.y * e.scale / 64 - e.host.scrollTop)]; })()"
        picked = keep.evaluate(inside)
        keep.evaluate("window.editor.setReading(true)")
        reading = keep.evaluate(inside)
        keep.evaluate("window.editor.setReading(false)")
        printed = keep.evaluate(inside)
        check('what is picked stays picked, where it stood in the window', picked[0] == 'Part 40 ' and 100 < picked[1] < 700 and all(one[0] == picked[0] and abs(one[1] - picked[1]) < 2 for one in (reading, printed)), (picked, reading, printed))
        keep.evaluate("() => { const e = window.editor; e.setReading(true); e.send(new window.wire.Request().press(window.wire.MOTION.docStart, false)); e.host.scrollTop = e.host.scrollHeight * 0.4; e.draw(); }")
        upright = keep.evaluate(at_top)
        keep.set_viewport_size({'width': 700, 'height': 400})
        keep.wait_for_timeout(300)
        turned = keep.evaluate(f"[{at_top}, window.editor.readingWidth]")
        keep.set_viewport_size({'width': 400, 'height': 700})
        keep.wait_for_timeout(300)
        check('turned on its side and back, the column keeps the paragraph at the top of the window', upright != 'Part 00' and turned[0] == upright and turned[1] > 600 and keep.evaluate(at_top) == upright, (upright, turned))
        keep.close()
        # In the column, a field or a picture that floats on the printed page shows, held or tapped, that page with it marked; nothing moves.
        printed = browser.new_page(viewport={'width': 400, 'height': 700}, has_touch=True)
        printed.goto(url.replace('index.html', 'plain.html'))
        printed.wait_for_function('window.editor !== undefined')
        before = printed.evaluate("""async () => {
            const e = window.editor, R = window.wire.Request, M = window.wire.MOTION;
            for (let n = 0; n < 40; n += 1) e.run('insert-text', { text: `Part ${n} ` + 'of the terms the parties agree to. '.repeat(1 + (n % 6)) }) && e.run('split-block');
            e.send(new R().press(M.docStart, false));
            for (let n = 0; n < 25; n += 1) e.send(new R().press(M.blockDown, false));
            e.run('insert-field', { id: 'floats', name: 'Sign', type: 'signature', width: 100 * 64, height: 30 * 64, x: 300 * 64, y: 40 * 64 });
            for (let n = 0; n < 5; n += 1) e.send(new R().press(M.blockDown, false));
            e.run('insert-image', { src: 'data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==', width: 80 * 64, height: 50 * 64, x: 60 * 64, y: 100 * 64 });
            await e.whenComplete();
            const text = e.ask('blocks').map((b) => b.text).join('|');
            return { field: e.ask('fields').find((f) => f.id === 'floats'), image: e.ask('images')[0], text };
        }""")
        printed.evaluate("""() => { const e = window.editor; e.setReading(true); const f = e.ask('fields').find((f) => f.id === 'floats');
            e.host.scrollTop = e.top(f.page) + f.y * e.scale / 64 - 300; e.draw(); e.holdField('floats'); }""")
        printed.wait_for_selector('.ed-printed')
        card = printed.evaluate("""(() => { const e = window.editor, card = document.querySelector('.ed-printed'), c = card.querySelector('canvas');
            const d = c.getContext('2d').getImageData(0, 0, c.width, c.height).data; let [l, t] = [c.width, c.height];
            for (let y = 0; y < c.height; y++) for (let x = 0; x < c.width; x++) { const i = (y * c.width + x) * 4; if (d[i] > 200 && d[i + 1] > 60 && d[i + 1] < 150 && d[i + 2] < 60) { l = Math.min(l, x); t = Math.min(t, y); } }
            return [card.textContent, l / c.width, t / c.width, e.reading]; })()""")
        sheet = 595 * 64
        check('a held field that floats on the printed page shows that page in the column, the field marked where it is printed', str(before['field']['page'] + 1) in card[0] and abs(card[1] - before['field']['x'] / sheet) < 0.03 and abs(card[2] - before['field']['y'] / sheet) < 0.03 and card[3] is True, (card, before['field']))
        printed.evaluate("""() => { const e = window.editor; e.holdField(null); const i = e.ask('images')[0]; e.host.scrollTop = e.top(i.page) + i.y * e.scale / 64 - 300; e.draw(); }""")
        gone = printed.evaluate("document.querySelectorAll('.ed-printed').length")
        tap = printed.evaluate("(() => { const e = window.editor, s = e.spot(e.ask('images')[0]), b = e.pages.getBoundingClientRect(); return [b.left + s.left + 10, b.top + s.top + 10, e.host.scrollTop]; })()")
        printed.touchscreen.tap(tap[0], tap[1])
        printed.wait_for_selector('.ed-printed')
        tapped = printed.evaluate("(() => { const e = window.editor, card = document.querySelector('.ed-printed').getBoundingClientRect(), i = e.boxOf(e.ask('images')[0]); return [document.querySelector('.ed-printed').textContent, e.host.scrollTop, card.right <= i.left || card.left >= i.left + i.width, card.toJSON(), i]; })()")
        printed.evaluate("window.editor.setReading(false)")
        after = printed.evaluate("({ field: window.editor.ask('fields').find((f) => f.id === 'floats'), image: window.editor.ask('images')[0], text: window.editor.ask('blocks').map((b) => b.text).join('|') })")
        check('a tapped picture that floats shows its printed page too, beside it where there is room, the column not moved, and nothing of the document changed', tapped[2] and gone == 0 and str(before['image']['page'] + 1) in tapped[0] and abs(tapped[1] - tap[2]) < 2 and after['text'] == before['text'] and all(after[kind][side] == before[kind][side] for kind in ('field', 'image') for side in ('page', 'x', 'y')), (gone, tapped, tap, after))
        printed.close()
        # A box shown large to be filled on a telephone fills the window's width, stands above what a keyboard leaves of the window, and goes back as it was; the document is untouched.
        large = browser.new_page(viewport={'width': 390, 'height': 800}, has_touch=True)
        large.goto(url.replace('index.html', 'plain.html'))
        large.wait_for_function('window.editor !== undefined')
        large.evaluate("""async () => {
            const e = window.editor;
            e.run('insert-field', { id: 'sign', name: 'Sign', type: 'signature', width: 120 * 64, height: 40 * 64, x: 240 * 64, y: 400 * 64 });
            e.run('insert-field', { id: 'name', name: 'Name', type: 'text' });
            for (let n = 0; n < 30; n += 1) e.run('insert-text', { text: 'of the terms the parties agree to. '.repeat(4) }) && e.run('split-block');
            await e.whenComplete();
            e.fitWidth();
            e.host.scrollTop = 0;
        }""")
        geometry = "JSON.stringify(window.editor.ask('fields').map((f) => [f.page, f.x, f.y, f.width, f.height]))"
        was = large.evaluate(f"[window.editor.zoom, window.editor.host.scrollTop, {geometry}]")
        shown = large.evaluate(f"""(() => {{ const e = window.editor; window.back = e.zoomTo(e.ask('fields').find((f) => f.id === 'sign'));
            const box = e.boxOf(e.ask('fields').find((f) => f.id === 'sign')), host = e.host.getBoundingClientRect();
            return [e.zoom, box.width, box.left + box.width / 2 - host.left, box.top + box.height / 2, e.host.clientWidth, {geometry}]; }})()""")
        wide = shown[4] - 2 * 48 * shown[0] * 96 / 72
        large.set_viewport_size({'width': 390, 'height': 250})
        large.wait_for_timeout(300)
        typing = large.evaluate("(() => { const e = window.editor, box = e.boxOf(e.ask('fields').find((f) => f.id === 'sign')); return [box.top, box.top + box.height]; })()")
        large.evaluate('window.back()')
        back = large.evaluate(f"[window.editor.zoom, window.editor.host.scrollTop, {geometry}]")
        check('a field shown large fills the window\'s width in its middle, stays above a keyboard, and the pages go back as they were', shown[0] > was[0] * 1.5 and abs(shown[1] - wide) < 2 and abs(shown[2] - shown[4] / 2) < 2 and 0 < typing[0] and typing[1] < 250 and back[:2] == was[:2] and shown[5] == back[2] == was[2], (was, shown, wide, typing, back))
        # Where the document is only read, a field in its line is told when tapped, not picked: no handles and no copy menu over it.
        tapped = large.evaluate("(() => { const e = window.editor; e.setEditable(false); window.told = []; e.onField = (f) => window.told.push(f.id); const box = e.boxOf(e.ask('fields').find((f) => f.id === 'name')); return [box.left + box.width / 2, box.top + box.height / 2]; })()")
        large.touchscreen.tap(tapped[0], tapped[1])
        large.wait_for_timeout(600)
        check('a field in its line tapped where the document is only read is told, and nothing is picked', large.evaluate("[window.told, window.editor.engine.picked_text(), document.querySelectorAll('.ed-handle').length]") == [['name'], '', 0], large.evaluate("[window.told, window.editor.engine.picked_text()]"))
        large.close()
        # The editor as an element of a page: it opens, says so, takes keys, tells of changes, and
        # leaves nothing behind when it is taken off the page; put back, it opens again.
        plain = browser.new_page(viewport={'width': 900, 'height': 700})
        faults = []
        plain.on('console', lambda m: faults.append(m.text) if m.type == 'error' else None)
        plain.on('pageerror', lambda e: faults.append(str(e)))
        plain.goto(url.replace('index.html', 'element.html'))
        plain.wait_for_function("window.heard.includes('ready')")
        element = "document.querySelector('ed-editor')"
        plain.evaluate(f"{element}.view.focus()")
        plain.keyboard.type('In an element.')
        told = plain.evaluate(f"[{element}.view.ask('blocks').map((block) => block.text), window.heard.includes('change'), {element}.seat, {element}.link, {element}.querySelectorAll('canvas').length > 0]")
        check('the editor as an element opens, takes keys and tells of changes', told == [['In an element.'], True, None, None, True], told)
        gone = plain.evaluate(f"(() => {{ const editor = {element}; editor.remove(); return [editor.view, editor.childElementCount]; }})()")
        plain.evaluate("(() => { window.heard = []; const editor = document.createElement('ed-editor'); editor.setAttribute('fonts', '[]'); editor.upload = async () => '/kept'; for (const name of ['ready', 'failed']) editor.addEventListener(name, () => window.heard.push(name)); document.body.append(editor); })()")
        plain.wait_for_function("window.heard.length > 0")
        again = plain.evaluate(f"[window.heard, typeof {element}.view.upload]")
        check('taken off the page it leaves nothing; put on again it opens, with what was set on it', gone == [None, 0] and again == [['ready'], 'function'] and not faults, (gone, again, faults))
        bar_checks(browser, url)
        look_checks(browser, url)
        narrow_bar_checks(browser, url)
        more_bar_checks(browser, url)
        table_bar_checks(browser, url)
        tip_checks(browser, url)
        table_grip_checks(browser, url)
        table_line_checks(browser, url)
        theme_checks(browser, url)
        room_checks(browser, url)
        round_three_checks(browser, url)
        grip_gap_checks(browser, url)
        round_four_checks(browser, url)
        carry_checks(browser, url)
        host_handle_checks(browser, url)
        host_link_checks(browser, url)
        host_find_checks(browser, url)
        field_name_checks(browser, url)
        menu_checks(browser, url)
        put_checks(browser, url)
        regular_title_checks(browser, url)
        one_cell_checks(browser, url)
        sheet_checks(browser, url)
        review_checks(browser, url)
        sections_checks(browser, url)
        word_contents_and_ends_checks(browser, url)
        synth_checks(browser, url)
        list_checks(browser, url)
        small_checks(browser, url)
        find_checks(browser, url)
        said_checks(browser, url)
        object_hands(browser, url)
        last_page_drag(browser, url)
        picture_checks(browser, url)
        ruler_checks(browser, url)
        spell_checks(browser, url)
        app_checks(browser, url)
        fold_checks(browser, url)
        clause_table_checks(browser, url)
        browser.close()
    print(f'web-test: {checks} checks passed in a browser')


main()
