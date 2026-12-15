// The docs' own chrome over mdBook's: brand, language switch, light and dark, on this page, previous and next.
(function () {
    const html = document.documentElement;
    const arabic = html.lang === 'ar';
    const words = arabic
        ? {
              other: 'English',
              otherLang: 'en',
              light: 'الوضع الفاتح',
              dark: 'الوضع الداكن',
              onPage: 'في هذه الصفحة',
              previous: 'السابق',
              next: 'التالي',
              edit: 'حسّن هذه الصفحة على GitHub',
              search: 'ابحث في التوثيق…',
              menu: 'القائمة',
              searchTitle: 'بحث (/)',
              github: 'المصدر على GitHub',
          }
        : {
              other: 'العربية',
              otherLang: 'ar',
              light: 'Light mode',
              dark: 'Dark mode',
              onPage: 'On this page',
              previous: 'Previous',
              next: 'Next',
              edit: 'Improve this page on GitHub',
              search: 'Search the docs…',
              menu: 'Menu',
              searchTitle: 'Search (/)',
              github: 'Source on GitHub',
          };

    const icon = {
        globe: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round"><circle cx="12" cy="12" r="9"/><path d="M3 12h18M12 3c2.5 2.8 3.7 5.8 3.7 9s-1.2 6.2-3.7 9c-2.5-2.8-3.7-5.8-3.7-9S9.5 5.8 12 3z"/></svg>',
        sun: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round"><circle cx="12" cy="12" r="4"/><path d="M12 2v2M12 20v2M4.9 4.9l1.4 1.4M17.7 17.7l1.4 1.4M2 12h2M20 12h2M4.9 19.1l1.4-1.4M17.7 6.3l1.4-1.4"/></svg>',
        moon: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M20 14.5A8 8 0 0 1 9.5 4 8 8 0 1 0 20 14.5z"/></svg>',
        pencil: '<svg viewBox="0 0 24 24" width="15" height="15" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M4 20h4L19 9l-4-4L4 16v4z"/></svg>',
    };

    const bookRoot = new URL(path_to_root, location.href);
    const siteRoot = arabic ? bookRoot : new URL('../', bookRoot);
    let page = decodeURI(location.pathname).slice(decodeURI(bookRoot.pathname).length) || 'index.html';
    if (page.endsWith('/')) {
        page += 'index.html';
    }

    function counterpart() {
        if (arabic) {
            const target = page === 'decisions.html' ? 'adr/index.html' : page;
            return new URL('en/' + target, siteRoot).href + location.hash;
        }
        const target = page.startsWith('adr/') ? 'decisions.html' : page;
        return new URL(target, siteRoot).href + (page.startsWith('adr/') ? '' : location.hash);
    }

    const dark = () => !html.classList.contains('light');

    function setTheme(next) {
        const button = document.getElementById('mdbook-theme-' + next);
        if (button) {
            button.click();
        }
        paintThemeButton();
    }

    let themeButton;
    function paintThemeButton() {
        if (!themeButton) {
            return;
        }
        themeButton.innerHTML = dark() ? icon.sun : icon.moon;
        themeButton.title = dark() ? words.light : words.dark;
        themeButton.setAttribute('aria-label', themeButton.title);
    }

    function chrome() {
        const title = document.querySelector('.menu-title');
        if (title) {
            title.innerHTML = '';
            const brand = document.createElement('a');
            brand.className = 'brand';
            brand.href = bookRoot.href;
            brand.innerHTML = '<span class="brand-mark">' + (arabic ? 'م' : 'E') + '</span>';
            brand.append(document.createTextNode(arabic ? 'المحرر' : 'Editor'));
            title.append(brand);
        }

        const right = document.querySelector('.right-buttons');
        if (right) {
            const language = document.createElement('a');
            language.className = 'site-button';
            language.href = counterpart();
            language.hreflang = words.otherLang;
            language.lang = words.otherLang;
            language.innerHTML = icon.globe + '<span class="label">' + words.other + '</span>';
            right.prepend(language);

            themeButton = document.createElement('button');
            themeButton.type = 'button';
            themeButton.className = 'icon-button';
            themeButton.addEventListener('click', () => setTheme(dark() ? 'light' : 'coal'));
            language.after(themeButton);
            paintThemeButton();

            const git = right.querySelector('a[href*="github.com"]:not([rel="edit"])');
            if (git) {
                git.title = words.github;
                git.setAttribute('aria-label', words.github);
            }
        }

        const search = document.getElementById('mdbook-searchbar');
        if (search) {
            search.placeholder = words.search;
        }
        const searchToggle = document.getElementById('mdbook-search-toggle');
        if (searchToggle) {
            searchToggle.title = words.searchTitle;
        }
        const sidebarToggle = document.getElementById('mdbook-sidebar-toggle');
        if (sidebarToggle) {
            sidebarToggle.title = words.menu;
        }
    }

    function footer() {
        const main = document.querySelector('#mdbook-content main');
        if (!main) {
            return;
        }
        const box = document.createElement('nav');
        box.className = 'page-footer';
        box.setAttribute('aria-label', arabic ? 'التنقل بين الصفحات' : 'Page navigation');
        const sidebarTitle = (href) => {
            const target = new URL(href, location.href).pathname;
            const link = Array.from(document.querySelectorAll('#mdbook-sidebar a')).find(
                (a) => a.href && new URL(a.href, location.href).pathname === target,
            );
            return link ? link.textContent.trim() : '';
        };
        for (const [rel, label] of [
            ['prev', words.previous],
            ['next', words.next],
        ]) {
            const link = document.querySelector('.nav-wrapper a[rel~="' + rel + '"]');
            if (!link) {
                continue;
            }
            const card = document.createElement('a');
            card.href = link.href;
            card.className = rel === 'prev' ? 'previous' : 'next';
            card.innerHTML = '<small></small><span></span>';
            card.querySelector('small').textContent = (rel === 'prev' ? (arabic ? '→ ' : '← ') : '') + label + (rel === 'next' ? (arabic ? ' ←' : ' →') : '');
            card.querySelector('span').textContent = sidebarTitle(link.href) || label;
            box.append(card);
        }
        const edit = document.querySelector('a[rel="edit"]');
        if (edit) {
            const card = document.createElement('a');
            card.href = edit.href;
            card.className = 'edit';
            card.innerHTML = icon.pencil + '<span></span>';
            card.querySelector('span').textContent = words.edit;
            card.style.gap = '6px';
            card.style.alignItems = 'center';
            box.append(card);
            edit.style.display = 'none';
        }
        if (box.children.length) {
            main.after(box);
        }
    }

    function onThisPage() {
        const heads = Array.from(document.querySelectorAll('#mdbook-content main h2[id], #mdbook-content main h3[id]'));
        if (heads.length < 2 || html.classList.contains('landing')) {
            return;
        }
        const toc = document.createElement('nav');
        toc.className = 'page-toc';
        toc.setAttribute('aria-label', words.onPage);
        toc.innerHTML = '<h2></h2>';
        toc.querySelector('h2').textContent = words.onPage;
        const links = heads.map((head) => {
            const link = document.createElement('a');
            link.href = '#' + head.id;
            link.textContent = head.textContent.trim();
            link.className = 'depth-' + head.tagName.slice(1);
            toc.append(link);
            return link;
        });
        document.body.append(toc);
        html.classList.add('has-toc');

        let ticking = false;
        const mark = () => {
            ticking = false;
            const line = window.innerHeight * 0.25;
            let current = 0;
            heads.forEach((head, i) => {
                if (head.getBoundingClientRect().top < line) {
                    current = i;
                }
            });
            links.forEach((link, i) => link.classList.toggle('active', i === current));
        };
        window.addEventListener(
            'scroll',
            () => {
                if (!ticking) {
                    ticking = true;
                    requestAnimationFrame(mark);
                }
            },
            { passive: true },
        );
        mark();
    }

    if (document.querySelector('#mdbook-content main .hero')) {
        html.classList.add('landing');
    }
    chrome();
    footer();
    onThisPage();
})();
