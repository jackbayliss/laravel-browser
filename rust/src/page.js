// Finds things on the page the way a person would, and checks what they'd see. The Go and Rust
// clients send this one file, so both find the same elements and fail with the same messages.
//
// It builds on the runtime that browser-driver puts in every page (globalThis.__driver), and
// answers { ok: true, value } or { ok: false, message, seen }. It only throws when the page goes
// away underneath it, which the clients take as "ask again on the next page".
(async ({ action, args, scopes, timeout }, script) => {
    const driver = globalThis.__driver;

    if (!driver || !document.documentElement) {
        throw new Error('driver runtime missing');
    }

    const deadline = performance.now() + timeout;

    const BUTTONS = 'button, input[type=submit], input[type=button], input[type=reset], input[type=image], [role=button], summary';
    const CLICKABLE = `a[href], ${BUTTONS}, [role=link], [role=tab], [role=menuitem], [role=option], [role=switch], [role=checkbox], [role=radio], [onclick]`;
    const TOGGLES = 'input[type=checkbox], input[type=radio], [role=checkbox], [role=radio], [role=switch]';
    const FIELDS = `input:not([type=hidden]):not([type=submit]):not([type=button]):not([type=reset]):not([type=image]), textarea, select, [contenteditable]:not([contenteditable=false]), [role=textbox], [role=combobox], ${TOGGLES}`;

    // Typing into these does nothing useful in Chrome, so their value is set instead.
    const PICKERS = ['date', 'time', 'datetime-local', 'month', 'week', 'color', 'range'];

    const tidy = (text) => (text ?? '').replace(/\s+/g, ' ').trim();
    const same = (a, b) => tidy(a).toLowerCase() === tidy(b).toLowerCase();
    const within = (text, part) => tidy(text).toLowerCase().includes(tidy(part).toLowerCase());
    const quote = (text) => `"${text}"`;

    const isVisible = (el) => {
        const rect = el.getBoundingClientRect();

        return rect.width > 0 && rect.height > 0 && el.checkVisibility({ visibilityProperty: true });
    };

    // Disabled by itself, or by the fieldset it's in.
    const isDisabled = (el) => el.matches(':disabled');

    const queryAll = (root, selector) => {
        try {
            return [...root.querySelectorAll(selector)];
        } catch {
            return [];
        }
    };

    const isSelector = (selector) => {
        try {
            document.createDocumentFragment().querySelector(selector);

            return true;
        } catch {
            return false;
        }
    };

    // "@save" finds the element a template marked for its tests, whichever attribute it used.
    const marked = (name) => ['dusk', 'data-test', 'data-testid', 'data-dusk']
        .map((attribute) => `[${attribute}="${CSS.escape(name)}"]`)
        .join(', ');

    const css = (selector) => selector.startsWith('@') ? marked(selector.slice(1)) : selector;

    // The element that steps look inside: the page, or what within() narrowed it to.
    const root = () => {
        let element = document;

        for (const scope of scopes) {
            const found = queryAll(element, css(scope));
            element = found.find(isVisible) ?? found[0];

            if (!element) {
                return null;
            }
        }

        return element;
    };

    const nameOfButton = (el) => [
        el instanceof HTMLInputElement ? (el.value || el.alt || (el.type === 'submit' ? 'Submit' : '')) : (el.innerText ?? el.textContent),
        el.getAttribute('aria-label'),
        el.title,
        // An icon button is known by its picture.
        ...[...el.querySelectorAll('img[alt], svg title')].map((icon) => icon.getAttribute?.('alt') ?? icon.textContent),
    ].filter((name) => tidy(name) !== '');

    // A label's own words, without the options of a list it's wrapped around.
    const wordsOf = (label) => {
        if (!label.querySelector('select')) {
            return label.innerText || label.textContent;
        }

        const copy = label.cloneNode(true);
        copy.querySelectorAll('select').forEach((list) => list.remove());

        return copy.textContent;
    };

    // What's written next to a field, without the "*" or ":" that often follows it.
    const labelsOf = (el) => [
        ...[...(el.labels ?? [])].map(wordsOf),
        ...(el.getAttribute('aria-labelledby') ?? '').split(/\s+/).filter(Boolean).map((id) => document.getElementById(id)?.textContent),
        el.getAttribute('aria-label'),
    ].map((label) => tidy(label).replace(/\s*[*:]+$/, '')).filter((label) => label !== '');

    const idsOf = (el) => [el.getAttribute('placeholder'), el.getAttribute('name'), el.id].filter(Boolean);

    // Ways to find an element, best first. The first way that finds a visible one wins, so an exact
    // label always beats one that only contains the words.
    const firstOf = (ways, accepts = isVisible) => {
        for (const way of ways) {
            const found = way().filter(accepts);

            if (found.length > 0) {
                return found[0];
            }
        }

        return null;
    };

    // The smallest elements whose own text matches, for clicking on something that isn't a button.
    const byText = (scope, matches) => queryAll(scope, '*').filter((el) => !['SCRIPT', 'STYLE', 'HEAD', 'TITLE'].includes(el.tagName)
        && matches(el.innerText ?? el.textContent)
        && ![...el.children].some((child) => matches(child.innerText ?? child.textContent)));

    const named = (elements, name) => [
        () => elements().filter((el) => nameOfButton(el).some((text) => same(text, name))),
        () => elements().filter((el) => el.id === name || el.getAttribute('name') === name),
    ];

    const finders = {
        button: (scope, name) => firstOf([
            ...named(() => queryAll(scope, BUTTONS), name),
            () => queryAll(scope, name),
            () => queryAll(scope, BUTTONS).filter((el) => nameOfButton(el).some((text) => within(text, name))),
        ]),

        clickable: (scope, name) => firstOf([
            ...named(() => queryAll(scope, CLICKABLE), name),
            () => byText(scope, (text) => same(text, name)),
            () => queryAll(scope, name),
            () => queryAll(scope, CLICKABLE).filter((el) => nameOfButton(el).some((text) => within(text, name))),
            () => byText(scope, (text) => within(text, name)),
        ]),

        // Design systems hide the real input and draw their own, so a hidden field still counts.
        field: (scope, name, kinds = FIELDS) => {
            const fields = () => queryAll(scope, kinds);
            const ways = [
                () => fields().filter((el) => labelsOf(el).some((label) => same(label, name))),
                () => fields().filter((el) => idsOf(el).some((id) => same(id, name))),
                () => queryAll(scope, name).filter((el) => el.matches(kinds)),
                () => fields().filter((el) => labelsOf(el).some((label) => within(label, name))),
            ];

            return firstOf(ways) ?? firstOf(ways, () => true);
        },
    };

    const find = (kind, name, kinds) => {
        const scope = root();

        if (!scope) {
            return null;
        }

        if (name.startsWith('@')) {
            const found = queryAll(scope, css(name));

            return found.find(isVisible) ?? (kind === 'field' ? found[0] : null) ?? null;
        }

        return finders[kind](scope, name, kinds);
    };

    // The driver acts on elements by number. An absolute path gets one for any element.
    const handleOf = (el) => {
        let path = '';

        for (let node = el; node instanceof Element; node = node.parentElement) {
            let index = 1;

            for (let sibling = node.previousElementSibling; sibling; sibling = sibling.previousElementSibling) {
                index++;
            }

            path = `/*[${index}]${path}`;
        }

        return `handle=${driver.locate('xpath', path)[0]}`;
    };

    // Resolves with the first thing check() returns, looking again whenever the page changes.
    const until = (check) => new Promise((resolve) => {
        const first = check();

        if (first) {
            return resolve(first);
        }

        const finish = (value) => {
            observer.disconnect();
            clearInterval(tick);
            resolve(value);
        };

        const look = () => {
            const value = check();

            if (value) {
                finish(value);
            } else if (performance.now() >= deadline) {
                finish(null);
            }
        };

        const observer = new MutationObserver(look);
        const tick = setInterval(look, 16);

        observer.observe(document, { subtree: true, childList: true, attributes: true, characterData: true });
    });

    const uniq = (items) => [...new Set(items.map(tidy).filter(Boolean))].slice(0, 12);

    // What was there instead, so a failed step shows what to write.
    const seenOf = {
        button: () => uniq(queryAll(root() ?? document, BUTTONS).filter(isVisible).map((el) => nameOfButton(el)[0])),
        clickable: () => uniq(queryAll(root() ?? document, CLICKABLE).filter(isVisible).map((el) => nameOfButton(el)[0])),
        field: (kinds = FIELDS) => uniq(queryAll(root() ?? document, kinds).map((el) => labelsOf(el)[0] ?? idsOf(el)[0])),
    };

    const ok = (value = null) => ({ ok: true, value });
    const failed = (message, seen = null) => ({ ok: false, message, seen });

    const describe = (el) => {
        const name = tidy(nameOfButton(el)[0]).slice(0, 40);

        return `<${el.tagName.toLowerCase()}${el.id ? ` id="${el.id}"` : ''}>${name ? ` ${quote(name)}` : ''}`;
    };

    // Why an element that's there can't be used.
    const blockedBy = (el) => {
        if (isDisabled(el) || el.getAttribute('aria-disabled') === 'true') return "it's disabled";
        if (el.readOnly) return "it's read-only";
        if (!isVisible(el)) return "it's hidden";

        const rect = el.getBoundingClientRect();
        const top = document.elementFromPoint(rect.left + rect.width / 2, rect.top + rect.height / 2);

        return top && top !== el && !el.contains(top) ? `${describe(top)} is covering it` : 'it never stopped moving';
    };

    const missingScope = () => {
        const typo = scopes.find((scope) => !isSelector(css(scope)));

        return failed(typo ? `${quote(typo)} isn't a CSS selector` : `${quote(scopes.join(' '))} isn't on the page`);
    };

    const missing = (what, name, seen) => root() ? failed(`there's no ${what} ${quote(name)}`, seen) : missingScope();

    // A test has one tab, so a link or form that would open another opens in this one instead. One
    // that opens in a frame of the page still does.
    const stayInTab = (el) => {
        const button = el.closest('button, input');

        for (const [opener, attribute] of [[el.closest('a'), 'target'], [button?.form, 'target'], [button, 'formtarget']]) {
            const target = opener?.getAttribute(attribute);

            if (target && !/^_(self|parent|top)$/i.test(target) && !document.querySelector(`iframe[name="${CSS.escape(target)}"]`)) {
                opener.setAttribute(attribute, '_self');
            }
        }
    };

    // Waits for an element that isn't disabled.
    const usable = (lookup) => until(() => {
        const el = lookup();

        return el && !isDisabled(el) && el;
    });

    // Waits for an element that can be clicked. One that's swapped for a new copy while it's being
    // checked, as a page rendering again does, is looked up again.
    const clickable = async (lookup, what, name, seen) => {
        let el = null;

        // Each look takes longer than the last, so a machine that's slow to draw still gets to see
        // the element come to rest.
        for (let patience = 250; performance.now() < deadline; patience *= 2) {
            el = await usable(lookup);

            if (!el) {
                break;
            }

            const handle = handleOf(el);

            try {
                await driver.point(handle, Math.min(patience, Math.max(deadline - performance.now(), 1)));
                stayInTab(el);

                return ok(handle);
            } catch {
                // Still moving, covered or disabled: look again until time runs out.
            }
        }

        el ??= lookup();

        return el ? failed(`the ${what} ${quote(name)} can't be clicked: ${blockedBy(el)}`) : missing(what, name, seen());
    };

    const isOn = (el) => el instanceof HTMLInputElement ? el.checked : el.getAttribute('aria-checked') === 'true';

    const isRadio = (el) => el.type === 'radio' || el.getAttribute('role') === 'radio';

    const editable = (el) => !isDisabled(el) && !el.readOnly && isVisible(el);

    const optionsOf = (list) => [...(list.options ?? [])];
    const choiceIn = (list, option) => optionsOf(list).find((o) => same(o.text, option)) ?? optionsOf(list).find((o) => o.value === option);

    const textOf = (el) => tidy(el.innerText ?? el.textContent);

    // The text as the template has it, for a page that shows it in capitals with CSS.
    const sourceOf = (el) => {
        const walker = document.createTreeWalker(el, NodeFilter.SHOW_TEXT, (node) => node.parentElement?.checkVisibility({ visibilityProperty: true })
            && !['SCRIPT', 'STYLE', 'NOSCRIPT'].includes(node.parentElement.tagName) ? NodeFilter.FILTER_ACCEPT : NodeFilter.FILTER_REJECT);
        let text = '';

        while (walker.nextNode()) {
            text += walker.currentNode.data;
        }

        return tidy(text);
    };

    const sees = (el, text) => textOf(el).includes(tidy(text)) || sourceOf(el).includes(tidy(text));

    const excerpt = (el) => {
        const text = el ? textOf(el) : '';

        return text === '' ? '(nothing)' : text.length > 400 ? `${text.slice(0, 400)}…` : text;
    };

    const body = () => scopes.length > 0 ? root() : document.body;
    const visibleAll = (selector) => queryAll(root() ?? document.createDocumentFragment(), css(selector)).filter(isVisible);

    // An assertion waits until what it says is true. `wrong` says what isn't, or null once it is.
    const holds = async (wrong) => await until(() => wrong() === null) ? ok() : failed(wrong() ?? 'it changed while it was being checked');

    const fieldHolds = async (name, kinds, wrong) => {
        const result = await until(() => {
            const el = find('field', name, kinds);

            return el && wrong(el) === null;
        });

        if (result) {
            return ok();
        }

        const el = find('field', name, kinds);

        return el ? failed(wrong(el) ?? 'it changed while it was being checked') : missing('field', name, seenOf.field(kinds));
    };

    const valueOf = (el) => el instanceof HTMLSelectElement || 'value' in el ? el.value : tidy(el.textContent);

    // Checks the first thing a CSS selector finds, hidden or not.
    const elementHolds = (selector, check) => holds(() => {
        if (!isSelector(css(selector))) return `${quote(selector)} isn't a CSS selector`;

        const el = queryAll(root() ?? document.createDocumentFragment(), css(selector))[0];

        return el ? check(el) : `${quote(selector)} isn't on the page`;
    });

    // The parts of the address, and the title, which are all compared the same ways.
    const parts = {
        path: () => location.pathname,
        URL: () => location.href,
        fragment: () => location.hash.slice(1),
        title: () => tidy(document.title),
    };

    const comparisons = {
        is: [(actual, expected) => actual === expected, 'be'],
        isNot: [(actual, expected) => actual !== expected, "isn't"],
        beginsWith: [(actual, expected) => actual.startsWith(expected), 'begin with'],
        endsWith: [(actual, expected) => actual.endsWith(expected), 'end with'],
        contains: [(actual, expected) => actual.includes(expected), 'contain'],
    };

    const linksNamed = (text) => queryAll(root() ?? document, 'a[href]')
        .filter((el) => isVisible(el) && nameOfButton(el).some((name) => within(name, text)));

    const actions = {
        press: (name) => clickable(() => find('button', name), 'button', name, seenOf.button),

        click: (name) => clickable(() => find('clickable', name), 'link or button', name, seenOf.clickable),

        // Says what to type into, or that the value is already in.
        async fill(name, value) {
            const wrongStep = (el) => {
                if (el.matches(TOGGLES)) return `${quote(name)} is a ${el.getAttribute('role') ?? el.type}, which is checked rather than filled`;
                if (el instanceof HTMLSelectElement) return `${quote(name)} is a list, so choose an option with select instead`;
                if (el.type === 'file') return `${quote(name)} takes a file, so use attach instead`;

                return null;
            };

            const el = await until(() => {
                const el = find('field', name);

                return el && (wrongStep(el) || editable(el)) && el;
            });

            if (!el) {
                const there = find('field', name);

                return there ? failed(`the field ${quote(name)} can't be filled: ${blockedBy(there)}`) : missing('field', name, seenOf.field());
            }

            if (wrongStep(el)) {
                return failed(wrongStep(el));
            }

            const handle = handleOf(el);

            if (PICKERS.includes(el.type)) {
                await driver.setValue(handle, value, 0);

                return valueOf(el) === value ? ok(null) : failed(`${quote(value)} isn't a ${el.type} that ${quote(name)} accepts`);
            }

            return ok(handle);
        },

        // The thing to click to turn a checkbox, radio or switch on or off, or null if it already is.
        async toggle(name, on) {
            const el = await until(() => find('field', name, TOGGLES));

            if (!el) {
                return missing('checkbox, radio or switch', name, seenOf.field(TOGGLES));
            }

            if (isOn(el) === on) {
                return ok(null);
            }

            if (!on && isRadio(el)) {
                return failed(`${quote(name)} is a radio button, so check another one instead`);
            }

            return clickable(() => {
                const el = find('field', name, TOGGLES);

                if (!el || isDisabled(el)) {
                    return el;
                }

                // A field too small to see has a label that does its clicking.
                return isVisible(el) && el.getBoundingClientRect().width > 2 ? el : [...(el.labels ?? [])].find(isVisible) ?? null;
            }, 'checkbox, radio or switch', name, () => seenOf.field(TOGGLES));
        },

        // Chooses from a native select here, or says what to click to open one that's made of divs.
        async select(name, option) {
            const lists = 'select, [role=combobox], [aria-haspopup=listbox]';

            const el = await usable(() => {
                const el = find('field', name, lists);

                if (!(el instanceof HTMLSelectElement)) return el;

                const choice = choiceIn(el, option);

                return choice && !isDisabled(choice) ? el : null;
            });

            if (!el) {
                const there = find('field', name, lists);

                if (!there) return missing('list', name, seenOf.field(lists));
                if (isDisabled(there)) return failed(`the list ${quote(name)} can't be changed: it's disabled`);
                if (choiceIn(there, option)) return failed(`the option ${quote(option)} can't be chosen: it's disabled`);

                return failed(`the list ${quote(name)} has no option ${quote(option)}`, uniq(optionsOf(there).map((o) => o.text)));
            }

            if (!(el instanceof HTMLSelectElement)) {
                return clickable(() => find('field', name, '[role=combobox], [aria-haspopup=listbox]'), 'list', name, () => []);
            }

            choiceIn(el, option).selected = true;

            el.dispatchEvent(new Event('input', { bubbles: true }));
            el.dispatchEvent(new Event('change', { bubbles: true }));

            return ok(null);
        },

        option: (option) => {
            const options = () => queryAll(document, '[role=option]').filter(isVisible);

            return clickable(
                () => options().find((el) => same(el.innerText, option)) ?? null,
                'option',
                option,
                () => uniq(options().map((el) => el.innerText)),
            );
        },

        async file(name) {
            const lookup = () => find('field', name, 'input[type=file]');
            const el = await usable(lookup);

            if (el) {
                return ok(handleOf(el));
            }

            return lookup() ? failed(`the file field ${quote(name)} can't be used: it's disabled`) : missing('file field', name, seenOf.field('input[type=file]'));
        },

        async element(name) {
            const lookup = () => find('field', name) ?? find('clickable', name);
            const el = await usable(lookup);

            if (el) {
                return ok(handleOf(el));
            }

            return lookup() ? failed(`${quote(name)} can't be typed into: it's disabled`) : missing('element', name, seenOf.field());
        },

        // Takes the address of a "#section" when its page is the one that's open. Chrome would only
        // scroll to it, so the page has to be reloaded to open it afresh.
        async moveTo(url) {
            const { href } = new URL(url);

            if (href.split('#')[0] !== location.href.split('#')[0]) {
                return ok(false);
            }

            history.replaceState(history.state, '', href);

            return ok(true);
        },

        // Waits for the page that replaces the one marked as reloading.
        async reloaded() {
            return await until(() => !globalThis.__reloading && document.readyState === 'complete') ? ok() : failed('it took too long to load');
        },

        async frame(selector) {
            const el = await until(() => visibleAll(selector).find((el) => el.matches('iframe, frame')));

            return el ? ok(handleOf(el)) : failed(`there's no frame ${quote(selector)}`);
        },

        // Says how two pictures differ, or "" if they don't. Chrome reads them, so neither client
        // needs an image library.
        async compareImages(expected, actual) {
            const pixels = async (base64) => {
                const image = await createImageBitmap(new Blob([Uint8Array.from(atob(base64), (c) => c.charCodeAt(0))]));
                const context = new OffscreenCanvas(image.width, image.height).getContext('2d');
                context.drawImage(image, 0, 0);

                return context.getImageData(0, 0, image.width, image.height);
            };
            const [before, after] = await Promise.all([pixels(expected), pixels(actual)]);

            if (before.width !== after.width || before.height !== after.height) {
                return ok(`the page is ${after.width}x${after.height}, and the picture is ${before.width}x${before.height}`);
            }

            let different = 0;

            for (let i = 0; i < before.data.length; i += 4) {
                if ([0, 1, 2, 3].some((channel) => before.data[i + channel] !== after.data[i + channel])) {
                    different++;
                }
            }

            return ok(different === 0 ? '' : `${different} pixels are different`);
        },

        async scope() {
            return await until(root) ? ok() : missingScope();
        },

        see: (text) => holds(() => {
            const el = body();

            return el && sees(el, text) ? null : `the page doesn't say ${quote(text)}\n\nIt says: ${excerpt(el)}`;
        }),

        dontSee: (text) => holds(() => {
            const el = body();

            return el && sees(el, text) ? `the page says ${quote(text)}\n\nIt says: ${excerpt(el)}` : null;
        }),

        seeIn: (selector, text) => holds(() => {
            const found = queryAll(root() ?? document.createDocumentFragment(), css(selector));
            const visible = found.filter(isVisible);

            if (!isSelector(css(selector))) return `${quote(selector)} isn't a CSS selector`;
            if (found.length === 0) return `${quote(selector)} isn't on the page`;
            if (visible.some((el) => sees(el, text))) return null;
            if (visible.length === 0 && sees(found[0], text)) return `${quote(selector)} says ${quote(text)}, but it's hidden`;

            return `${quote(selector)} doesn't say ${quote(text)}\n\nIt says: ${excerpt(visible[0] ?? found[0])}`;
        }),

        pathIs: (path) => holds(() => {
            const actual = path.includes('?') ? location.pathname + location.search : location.pathname;
            const pattern = new RegExp(`^${path.split('*').map((part) => part.replace(/[.+?^${}()|[\]\\]/g, '\\$&')).join('.*')}$`);

            return pattern.test(actual) ? null : `the page is ${quote(actual)}, not ${quote(path)}`;
        }),

        title: (title) => holds(() => tidy(document.title) === tidy(title) ? null : `the title is ${quote(document.title)}, not ${quote(title)}`),

        visible: (selector) => holds(() => {
            if (!isSelector(css(selector))) return `${quote(selector)} isn't a CSS selector`;

            return visibleAll(selector).length > 0 ? null : `${quote(selector)} isn't on the page`;
        }),

        missing: (selector) => holds(() => {
            if (!isSelector(css(selector))) return `${quote(selector)} isn't a CSS selector`;

            return visibleAll(selector).length === 0 ? null : `${quote(selector)} is on the page`;
        }),

        count: (selector, count) => holds(() => {
            if (!isSelector(css(selector))) return `${quote(selector)} isn't a CSS selector`;

            const found = visibleAll(selector).length;

            return found === count ? null : `there are ${found} of ${quote(selector)} on the page, not ${count}`;
        }),

        value: (name, value) => fieldHolds(name, undefined, (el) => valueOf(el) === value
            || (el instanceof HTMLSelectElement && [...el.selectedOptions].some((o) => same(o.text, value)))
            ? null : `the field ${quote(name)} has ${quote(valueOf(el))}, not ${quote(value)}`),

        valueIsNot: (name, value) => fieldHolds(name, undefined, (el) => valueOf(el) !== value
            ? null : `the field ${quote(name)} has ${quote(value)}`),

        checked: (name, on) => fieldHolds(name, TOGGLES, (el) => isOn(el) === on ? null : `${quote(name)} is ${on ? 'not checked' : 'checked'}`),

        async enabled(name, on) {
            const lookup = () => find('field', name) ?? find('clickable', name);
            const isEnabled = (el) => !isDisabled(el) && el.getAttribute('aria-disabled') !== 'true';

            if (await until(() => {
                const el = lookup();

                return el && isEnabled(el) === on;
            })) {
                return ok();
            }

            return lookup() ? failed(`${quote(name)} is ${on ? 'disabled' : 'enabled'}`) : missing('field or button', name, uniq([...seenOf.field(), ...seenOf.clickable()]));
        },

        async text(selector) {
            const el = await until(() => visibleAll(selector)[0]);

            return el ? ok(textOf(el)) : failed(`${quote(selector)} ${isSelector(css(selector)) ? "isn't on the page" : "isn't a CSS selector"}`);
        },
        dontSeeIn: (selector, text) => elementHolds(selector, (el) => isVisible(el) && sees(el, text)
            ? `${quote(selector)} says ${quote(text)}` : null),

        seeAnythingIn: (selector) => elementHolds(selector, (el) => textOf(el) === '' ? `${quote(selector)} says nothing` : null),

        seeNothingIn: (selector) => elementHolds(selector, (el) => textOf(el) === '' ? null : `${quote(selector)} says ${quote(excerpt(el))}`),

        seeLink: (text, want) => holds(() => (linksNamed(text).length > 0) === want
            ? null : `there's ${want ? 'no' : 'a'} link ${quote(text)}`),

        compare: (part, comparison, expected) => holds(() => {
            const [matches, words] = comparisons[comparison];
            const actual = parts[part]();

            if (matches(actual, expected)) return null;

            return comparison === 'isNot'
                ? `the ${part} is ${quote(actual)}`
                : `the ${part} is ${quote(actual)}, but it should ${words} ${quote(expected)}`;
        }),

        query: (name, value, want) => holds(() => {
            const query = new URLSearchParams(location.search);
            const found = query.has(name) && (value === null || query.getAll(name).includes(value));

            if (found === want) return null;

            const described = value === null ? quote(name) : `${quote(name)} set to ${quote(value)}`;

            return `the query string ${want ? "doesn't have" : 'has'} ${described}: it's ${quote(location.search)}`;
        }),

        attribute: (selector, name, comparison, expected) => elementHolds(selector, (el) => {
            const actual = el.getAttribute(name);

            if (comparison === 'missing') return actual === null ? null : `${quote(selector)} has the attribute ${quote(name)}`;
            if (actual === null) return `${quote(selector)} has no attribute ${quote(name)}`;

            const passes = { is: actual === expected, contains: actual.includes(expected), lacks: !actual.includes(expected) };

            return passes[comparison] ? null : `the attribute ${quote(name)} of ${quote(selector)} is ${quote(actual)}`;
        }),

        present: (selector, want) => holds(() => {
            if (!isSelector(css(selector))) return `${quote(selector)} isn't a CSS selector`;

            const found = queryAll(root() ?? document.createDocumentFragment(), css(selector)).length > 0;

            return found === want ? null : `${quote(selector)} ${want ? "isn't" : 'is'} on the page`;
        }),

        focused: (name, want) => fieldHolds(name, undefined, (el) => (el.getRootNode().activeElement === el) === want
            ? null : `${quote(name)} ${want ? "doesn't have" : 'has'} the focus`),

        selected: (name, value, want) => fieldHolds(name, 'select', (el) => {
            const chosen = [...el.selectedOptions].some((o) => o.value === value || same(o.text, value));

            return chosen === want ? null : `the list ${quote(name)} ${want ? "doesn't have" : 'has'} ${quote(value)} selected`;
        }),

        indeterminate: (name) => fieldHolds(name, TOGGLES, (el) => el.indeterminate || el.getAttribute('aria-checked') === 'mixed'
            ? null : `${quote(name)} isn't indeterminate`),

        source: (html, want) => holds(() => document.documentElement.outerHTML.includes(html) === want
            ? null : `the page's HTML ${want ? "doesn't have" : 'has'} ${quote(html)}`),

        async script(expected) {
            let actual;

            let passes = false;

            do {
                actual = JSON.stringify(await script()) ?? 'null';
                passes = actual === JSON.stringify(expected);
            } while (!passes && performance.now() < deadline && await new Promise((resolve) => setTimeout(() => resolve(true), 16)));

            return passes ? ok() : failed(`the script returned ${actual}, not ${JSON.stringify(expected)}`);
        },

        noBrokenImages: () => holds(() => {
            const broken = queryAll(root() ?? document, 'img').find((img) => !img.complete || (img.getAttribute('src') && img.naturalWidth === 0));

            return broken ? `the image ${quote(broken.getAttribute('src'))} didn't load` : null;
        }),

        // Waits out the time for a dialog, which stops the page answering at all when it opens.
        async dialog() {
            await until(() => false);

            return failed('no dialog opened');
        },

        async valueOfField(name) {
            const el = await until(() => find('field', name));

            return el ? ok(valueOf(el)) : missing('field', name, seenOf.field());
        },

        async attributeOf(selector, name) {
            const el = await until(() => queryAll(root() ?? document, css(selector))[0]);

            return el ? ok(el.getAttribute(name) ?? '') : failed(`${quote(selector)} isn't on the page`);
        },

        async scrollTo(name) {
            const el = await until(() => find('clickable', name));

            if (!el) return missing('element', name, seenOf.clickable());

            el.scrollIntoView({ block: 'center', inline: 'center', behavior: 'instant' });

            return ok();
        },
    };

    return actions[action](...args);
})
