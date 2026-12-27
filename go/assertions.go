package browser

import (
	"encoding/json"
	"fmt"
	"strings"
)

// AssertDontSeeIn fails the test if the part of the page that selector finds shows text.
func (p *Page) AssertDontSeeIn(selector, text string) *Page {
	p.t.Helper()
	p.run(fmt.Sprintf("not see %q in %q", text, selector), "dontSeeIn", selector, text)

	return p
}

// AssertSeeAnythingIn fails the test if the part of the page that selector finds says nothing.
func (p *Page) AssertSeeAnythingIn(selector string) *Page {
	p.t.Helper()
	p.run("see anything in "+quote(selector), "seeAnythingIn", selector)

	return p
}

// AssertSeeNothingIn fails the test if the part of the page that selector finds says anything.
func (p *Page) AssertSeeNothingIn(selector string) *Page {
	p.t.Helper()
	p.run("see nothing in "+quote(selector), "seeNothingIn", selector)

	return p
}

// AssertSeeLink fails the test unless the page has a link named text.
func (p *Page) AssertSeeLink(text string) *Page {
	p.t.Helper()
	p.run("see the link "+quote(text), "seeLink", text, true)

	return p
}

// AssertDontSeeLink fails the test if the page has a link named text.
func (p *Page) AssertDontSeeLink(text string) *Page {
	p.t.Helper()
	p.run("not see the link "+quote(text), "seeLink", text, false)

	return p
}

// AssertPathIsNot fails the test if the page stays at path.
func (p *Page) AssertPathIsNot(path string) *Page {
	p.t.Helper()

	return p.compare("not be at "+quote(path), "path", "isNot", p.server.path(path))
}

// AssertPathBeginsWith fails the test unless the path begins with prefix.
func (p *Page) AssertPathBeginsWith(prefix string) *Page {
	p.t.Helper()

	return p.compare("be under "+quote(prefix), "path", "beginsWith", prefix)
}

// AssertPathEndsWith fails the test unless the path ends with suffix.
func (p *Page) AssertPathEndsWith(suffix string) *Page {
	p.t.Helper()

	return p.compare("be at a path ending "+quote(suffix), "path", "endsWith", suffix)
}

// AssertPathContains fails the test unless the path contains part.
func (p *Page) AssertPathContains(part string) *Page {
	p.t.Helper()

	return p.compare("be at a path with "+quote(part), "path", "contains", part)
}

// AssertURLIs fails the test unless the whole address is url, which may be a path or one of the
// application's own links.
func (p *Page) AssertURLIs(url string) *Page {
	p.t.Helper()

	return p.compare("be at "+quote(url), "URL", "is", p.server.address(url))
}

// AssertFragmentIs fails the test unless the part of the address after "#" is fragment.
func (p *Page) AssertFragmentIs(fragment string) *Page {
	p.t.Helper()

	return p.compare("have the fragment "+quote(fragment), "fragment", "is", fragment)
}

// AssertFragmentIsNot fails the test if the part of the address after "#" is fragment.
func (p *Page) AssertFragmentIsNot(fragment string) *Page {
	p.t.Helper()

	return p.compare("not have the fragment "+quote(fragment), "fragment", "isNot", fragment)
}

// AssertFragmentBeginsWith fails the test unless the part of the address after "#" begins with
// prefix.
func (p *Page) AssertFragmentBeginsWith(prefix string) *Page {
	p.t.Helper()

	return p.compare("have a fragment beginning "+quote(prefix), "fragment", "beginsWith", prefix)
}

// AssertTitleContains fails the test unless the page's title contains text.
func (p *Page) AssertTitleContains(text string) *Page {
	p.t.Helper()

	return p.compare("have a title with "+quote(text), "title", "contains", text)
}

func (p *Page) compare(what, part, comparison, expected string) *Page {
	p.t.Helper()
	p.run(what, "compare", part, comparison, expected)

	return p
}

// AssertQueryStringPresent fails the test unless the query string has name, with any value.
func (p *Page) AssertQueryStringPresent(name string) *Page {
	p.t.Helper()
	p.run("have "+quote(name)+" in the query string", "query", name, nil, true)

	return p
}

// AssertQueryStringHas fails the test unless the query string has name set to value:
//
//	page.AssertQueryStringHas("sort", "name")
func (p *Page) AssertQueryStringHas(name, value string) *Page {
	p.t.Helper()
	p.run(fmt.Sprintf("have %q set to %q in the query string", name, value), "query", name, value, true)

	return p
}

// AssertQueryStringMissing fails the test if the query string has name.
func (p *Page) AssertQueryStringMissing(name string) *Page {
	p.t.Helper()
	p.run("not have "+quote(name)+" in the query string", "query", name, nil, false)

	return p
}

// AssertAttribute fails the test unless an attribute of what selector finds is value.
func (p *Page) AssertAttribute(selector, name, value string) *Page {
	p.t.Helper()

	return p.attribute(selector, name, "is", value)
}

// AssertAttributeContains fails the test unless the attribute contains value.
func (p *Page) AssertAttributeContains(selector, name, value string) *Page {
	p.t.Helper()

	return p.attribute(selector, name, "contains", value)
}

// AssertAttributeDoesntContain fails the test if the attribute contains value.
func (p *Page) AssertAttributeDoesntContain(selector, name, value string) *Page {
	p.t.Helper()

	return p.attribute(selector, name, "lacks", value)
}

// AssertAttributeMissing fails the test if what selector finds has the attribute.
func (p *Page) AssertAttributeMissing(selector, name string) *Page {
	p.t.Helper()

	return p.attribute(selector, name, "missing", "")
}

// AssertAriaAttribute fails the test unless the "aria-" attribute of what selector finds is value.
func (p *Page) AssertAriaAttribute(selector, name, value string) *Page {
	p.t.Helper()

	return p.attribute(selector, "aria-"+name, "is", value)
}

// AssertDataAttribute fails the test unless the "data-" attribute of what selector finds is value.
func (p *Page) AssertDataAttribute(selector, name, value string) *Page {
	p.t.Helper()

	return p.attribute(selector, "data-"+name, "is", value)
}

func (p *Page) attribute(selector, name, comparison, expected string) *Page {
	p.t.Helper()
	p.run(fmt.Sprintf("check the %s of %q", name, selector), "attribute", selector, name, comparison, expected)

	return p
}

// AssertPresent fails the test unless the page has something that selector finds, hidden or not.
func (p *Page) AssertPresent(selector string) *Page {
	p.t.Helper()
	p.run("have "+quote(selector), "present", selector, true)

	return p
}

// AssertNotPresent fails the test if the page has anything that selector finds, even hidden.
func (p *Page) AssertNotPresent(selector string) *Page {
	p.t.Helper()
	p.run("not have "+quote(selector), "present", selector, false)

	return p
}

// AssertFocused fails the test unless the field, named by its label, has the focus.
func (p *Page) AssertFocused(field string) *Page {
	p.t.Helper()
	p.run("focus "+quote(field), "focused", field, true)

	return p
}

// AssertNotFocused fails the test if the field has the focus.
func (p *Page) AssertNotFocused(field string) *Page {
	p.t.Helper()
	p.run("leave "+quote(field), "focused", field, false)

	return p
}

// AssertSelected fails the test unless the option, named by its text or value, is chosen in a list.
func (p *Page) AssertSelected(field, option string) *Page {
	p.t.Helper()
	p.run(fmt.Sprintf("have %q selected in %q", option, field), "selected", field, option, true)

	return p
}

// AssertNotSelected fails the test if the option is chosen.
func (p *Page) AssertNotSelected(field, option string) *Page {
	p.t.Helper()
	p.run(fmt.Sprintf("not have %q selected in %q", option, field), "selected", field, option, false)

	return p
}

// AssertValueIsNot fails the test if the field holds value.
func (p *Page) AssertValueIsNot(field, value string) *Page {
	p.t.Helper()

	what := fmt.Sprintf("have something other than %q in %q", value, field)
	if actual := p.Value(field); actual == value {
		p.fail(what, "the field "+quote(field)+" has "+quote(actual), nil)
	}

	return p
}

// AssertIndeterminate fails the test unless a checkbox is neither on nor off.
func (p *Page) AssertIndeterminate(field string) *Page {
	p.t.Helper()
	p.run("have "+quote(field)+" indeterminate", "indeterminate", field)

	return p
}

// AssertSourceHas fails the test unless the page's HTML has html.
func (p *Page) AssertSourceHas(html string) *Page {
	p.t.Helper()
	p.run("have "+quote(html)+" in its HTML", "source", html, true)

	return p
}

// AssertSourceMissing fails the test if the page's HTML has html.
func (p *Page) AssertSourceMissing(html string) *Page {
	p.t.Helper()
	p.run("not have "+quote(html)+" in its HTML", "source", html, false)

	return p
}

// AssertScript fails the test unless the JavaScript expression comes to be expected:
//
//	page.AssertScript("document.querySelectorAll('li').length", 3)
func (p *Page) AssertScript(javascript string, expected any) *Page {
	p.t.Helper()
	p.runScript("have "+quote(javascript)+" return what's expected", javascript, "script", expected)

	return p
}

// AssertNoBrokenImages fails the test if a picture on the page didn't load.
func (p *Page) AssertNoBrokenImages() *Page {
	p.t.Helper()
	p.run("show every image", "noBrokenImages")

	return p
}

// AssertNoConsoleLogs fails the test if the page has written anything to the console.
func (p *Page) AssertNoConsoleLogs() *Page {
	p.t.Helper()

	p.consoleErrors()
	for _, log := range *p.logs {
		if !strings.Contains(log.Message, "/favicon.ico") {
			p.fail("run without console logs", log.Message, nil)
		}
	}

	return p
}

// AssertNoSmoke fails the test if anything was written to the console, including errors.
func (p *Page) AssertNoSmoke() *Page {
	p.t.Helper()

	return p.AssertNoJavaScriptErrors().AssertNoConsoleLogs()
}

// AssertDialogOpened fails the test unless an alert, confirm, or prompt saying message opens.
// Answer it with AcceptDialog, AnswerDialog, or DismissDialog.
func (p *Page) AssertDialogOpened(message string) *Page {
	p.t.Helper()

	what := "see the dialog " + quote(message)
	var dialog struct {
		Message string `json:"message"`
	}
	if err := p.tab.send("dialog", nil, &dialog); err == nil && dialog.Message == "" {
		// The page stops answering once a dialog opens, so no answer means there's one.
		question, _ := json.Marshal(map[string]any{"action": "dialog", "args": []any{}, "scopes": []string{}, "timeout": p.tab.timeout.Milliseconds()})
		var reply *answer
		if err := p.tab.send("evaluate", map[string]any{"expression": "(" + runtimeJS + ")(" + string(question) + ")"}, &reply); err != nil {
			p.fail(what, err.Error(), nil)
		}
		if reply != nil {
			p.fail(what, reply.Message, nil)
		}
		p.tab.send("dialog", nil, &dialog)
	}
	if dialog.Message != message {
		p.fail(what, "the dialog says "+quote(dialog.Message), nil)
	}

	return p
}

// Value returns what's in a field, named by its label.
func (p *Page) Value(field string) string {
	p.t.Helper()

	var value string
	json.Unmarshal(p.run("read "+quote(field), "valueOfField", field), &value)

	return value
}

// Attribute returns an attribute of the first thing selector finds, or "" if it hasn't got it.
func (p *Page) Attribute(selector, name string) string {
	p.t.Helper()

	var value string
	json.Unmarshal(p.run("read "+quote(selector), "attributeOf", selector, name), &value)

	return value
}

// Content returns the page's HTML.
func (p *Page) Content() string {
	p.t.Helper()

	content, _ := p.Script("document.documentElement.outerHTML").(string)

	return content
}

// Title returns the page's title.
func (p *Page) Title() string {
	p.t.Helper()

	title, _ := p.Script("document.title").(string)

	return title
}
