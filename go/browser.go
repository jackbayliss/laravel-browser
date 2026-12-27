// Package browser adds browser testing to Laravel for Go. Write end-to-end tests that run in real
// Chrome and read like plain English:
//
//	func TestGuestsCanSignUp(t *testing.T) {
//		client := tests.New(t)
//
//		browser.Visit(t, client, "/register").
//			Fill("Name", "Taylor Otwell").
//			Fill("Email", "taylor@laravel.com").
//			Press("Sign up").
//			AssertSee("Welcome, Taylor")
//	}
//
// There's nothing to set up. browser-driver (github.com/jackbayliss/browser-driver) drives the Chrome
// you already have, and it opens the test's own application: the same database transaction, fakes,
// clock, and logged-in user.
//
// Name things as they appear on the page, such as a field's label or a button's text. A field's
// name or placeholder works too, and so does a CSS selector, or "@save" for an element marked
// dusk="save", data-test="save", or data-testid="save".
//
// Every step waits up to five seconds for what it needs, so tests never sleep. WaitUpTo gives a slow
// page longer. A step that can't be done stops the test and says what was on the page instead.
package browser

import (
	_ "embed"
	"encoding/json"
	"fmt"
	"os"
	"path/filepath"
	"regexp"
	"strings"
	"testing"
	"time"

	"go.laravel.com/laraveltest"
)

// timeout is how long each step waits for what it needs, until WaitUpTo changes it.
const timeout = 5 * time.Second

//go:embed page.js
var runtimeJS string

// Page is a page open in the browser. Its steps run in order, and return it for chaining.
type Page struct {
	t      testing.TB
	server *server
	tab    *connection
	scopes []string
	logs   *[]logEntry
}

type logEntry struct {
	Level   string `json:"level"`
	Message string `json:"message"`
}

// Visit opens path in a browser. Give it the client from tests.New, or one that acts as a user to
// start logged in:
//
//	browser.Visit(t, client.ActingAs(&user), "/dashboard").AssertSee("Hello, Taylor")
//
// The path may be one of the application's own URLs, such as from client.Route or
// client.SignedRoute.
//
// Each call opens a browser of its own. To use two at once, such as both sides of a chat, give the
// second one client.NewBrowser(), so they don't share cookies.
func Visit(t testing.TB, client *laraveltest.Client, path string) *Page {
	t.Helper()

	tab, err := open(timeout)
	if err != nil {
		t.Fatalf("browser: %v", err)
	}
	// The page closes before the server does, so its open requests don't hold the server up.
	server := serve(t, client)
	t.Cleanup(func() { tab.conn.Close() })

	page := &Page{t: t, server: server, tab: tab, logs: &[]logEntry{}}

	return page.Visit(path)
}

// Visit goes to another path of the application, or to a full URL.
func (p *Page) Visit(path string) *Page {
	p.t.Helper()

	return p.open("visit "+quote(path), p.server.address(path))
}

// isURL reports whether path is a full URL, rather than a path with one in its query string, such
// as "/login?next=https://laravel.com".
func isURL(path string) bool {
	scheme, _, found := strings.Cut(path, "://")

	return found && !strings.ContainsAny(scheme, "/?#")
}

func (p *Page) open(what, url string) *Page {
	p.t.Helper()

	// Chrome only scrolls when it's sent to a "#section" of the page that's open, so that's reloaded.
	if strings.Contains(url, "#") && string(p.run(what, "moveTo", url)) == "true" {
		p.do(what, "evaluate", map[string]any{"expression": "globalThis.__reloading = true; location.reload()"})
		p.run(what, "reloaded")

		return p
	}
	p.do(what, "goto", map[string]any{"url": url})

	return p
}

// Back goes back a page, as the browser's back button does.
func (p *Page) Back() *Page {
	p.t.Helper()
	p.do("go back", "back", nil)

	return p
}

// Forward goes forward a page, as the browser's forward button does.
func (p *Page) Forward() *Page {
	p.t.Helper()
	p.do("go forward", "forward", nil)

	return p
}

// Refresh loads the page again.
func (p *Page) Refresh() *Page {
	p.t.Helper()

	return p.open("refresh the page", p.URL())
}

// Fill types value into a field, replacing what's there. Name the field by its label:
//
//	page.Fill("Email address", "taylor@laravel.com")
//
// Dates and times are written as HTML has them, such as 2026-12-25 and 14:30.
func (p *Page) Fill(field, value string) *Page {
	p.t.Helper()
	p.act("fill "+quote(field), "fill", "fill", map[string]any{"text": value}, field, value)

	return p
}

// Press presses a button, named by its text. If that loads a page, Press waits for it.
func (p *Page) Press(button string) *Page {
	p.t.Helper()
	p.act("press "+quote(button), "press", "click", nil, button)

	return p
}

// Click clicks a link, or anything else on the page, named by its text. If that loads a page,
// Click waits for it.
func (p *Page) Click(name string) *Page {
	p.t.Helper()
	p.act("click "+quote(name), "click", "click", nil, name)

	return p
}

// Check turns on a checkbox or switch, or chooses a radio button, named by its label.
func (p *Page) Check(field string) *Page {
	p.t.Helper()
	p.act("check "+quote(field), "toggle", "click", nil, field, true)

	return p
}

// Uncheck turns off a checkbox or switch, named by its label. A radio button only turns off when
// another is chosen, so Check that one instead.
func (p *Page) Uncheck(field string) *Page {
	p.t.Helper()
	p.act("uncheck "+quote(field), "toggle", "click", nil, field, false)

	return p
}

// Select chooses an option, named by its text, from a list, named by its label:
//
//	page.Select("Country", "Denmark")
func (p *Page) Select(field, option string) *Page {
	p.t.Helper()

	what := fmt.Sprintf("select %q from %q", option, field)
	if p.act(what, "select", "click", nil, field, option) {
		p.act(what, "option", "click", nil, option)
	}

	return p
}

// Attach chooses files in a file field, named by its label. Paths are relative to the test.
func (p *Page) Attach(field string, files ...string) *Page {
	p.t.Helper()

	what := "attach a file to " + quote(field)
	paths := make([]string, len(files))
	for i, file := range files {
		path, err := filepath.Abs(file)
		if err != nil {
			p.fail(what, err.Error(), nil)
		}
		if info, err := os.Stat(path); err != nil || info.IsDir() {
			p.fail(what, "there's no file at "+path, nil)
		}
		paths[i] = path
	}
	p.act(what, "file", "setFiles", map[string]any{"files": paths}, field)

	return p
}

// Keys types into a field or element key by key, after what's already there. Put special keys in
// braces:
//
//	page.Keys("Search", "laravel", "{enter}")
func (p *Page) Keys(field string, keys ...string) *Page {
	p.t.Helper()
	p.act("type into "+quote(field), "element", "keys", map[string]any{"keys": keys}, field)

	return p
}

// Within runs steps inside one part of the page, found by a CSS selector, so "Delete" means the
// button in that part:
//
//	page.Within("#post-7", func(post *browser.Page) {
//		post.Press("Delete")
//	})
func (p *Page) Within(selector string, steps func(part *Page)) *Page {
	p.t.Helper()

	part := *p
	part.scopes = append(append([]string(nil), p.scopes...), selector)
	part.run("look within "+quote(selector), "scope")
	steps(&part)

	return p
}

// WaitUpTo changes how long the steps after it wait, for a page that needs more than the usual five
// seconds. They still carry on as soon as they can:
//
//	page.Press("Create report").WaitUpTo(time.Minute).AssertSee("Your report is ready")
func (p *Page) WaitUpTo(timeout time.Duration) *Page {
	p.tab.timeout = timeout

	return p
}

// AcceptDialog answers OK to the alert or confirm on the page.
func (p *Page) AcceptDialog() *Page {
	p.t.Helper()
	p.do("accept the dialog", "handleDialog", map[string]any{"accept": true})

	return p
}

// AnswerDialog answers the prompt on the page with text.
func (p *Page) AnswerDialog(text string) *Page {
	p.t.Helper()
	p.do("answer the dialog", "handleDialog", map[string]any{"accept": true, "text": text})

	return p
}

// DismissDialog answers Cancel to the confirm or prompt on the page.
func (p *Page) DismissDialog() *Page {
	p.t.Helper()
	p.do("dismiss the dialog", "handleDialog", map[string]any{"accept": false})

	return p
}

// Resize changes the size of the page, in CSS pixels.
func (p *Page) Resize(width, height int) *Page {
	p.t.Helper()

	return p.resize(width, height, false)
}

// OnMobile shows the page at the size of a phone.
func (p *Page) OnMobile() *Page {
	p.t.Helper()

	return p.resize(390, 844, true)
}

func (p *Page) resize(width, height int, mobile bool) *Page {
	p.t.Helper()
	p.do("resize the page", "cdp", map[string]any{"method": "Emulation.setDeviceMetricsOverride", "params": map[string]any{
		"width": width, "height": height, "deviceScaleFactor": 1, "mobile": mobile,
	}})

	return p
}

// InDarkMode shows the page as it is to someone whose device is in dark mode.
func (p *Page) InDarkMode() *Page {
	p.t.Helper()
	p.do("turn on dark mode", "cdp", map[string]any{"method": "Emulation.setEmulatedMedia", "params": map[string]any{
		"features": []map[string]string{{"name": "prefers-color-scheme", "value": "dark"}},
	}})

	return p
}

// AssertSee fails the test unless the page shows text, waiting for it to appear. Text that's on the
// page but hidden doesn't count.
func (p *Page) AssertSee(text string) *Page {
	p.t.Helper()
	p.run("see "+quote(text), "see", text)

	return p
}

// AssertDontSee fails the test if the page still shows text, after waiting for it to go away.
func (p *Page) AssertDontSee(text string) *Page {
	p.t.Helper()
	p.run("not see "+quote(text), "dontSee", text)

	return p
}

// AssertSeeIn fails the test unless the part of the page that selector finds shows text.
func (p *Page) AssertSeeIn(selector, text string) *Page {
	p.t.Helper()
	p.run(fmt.Sprintf("see %q in %q", text, selector), "seeIn", selector, text)

	return p
}

// AssertPathIs fails the test unless the page is at path, waiting for it to get there. "*" matches
// anything, as in "/posts/*", and a path with a "?" is compared with its query string.
func (p *Page) AssertPathIs(path string) *Page {
	p.t.Helper()
	path = p.server.path(path)
	p.run("be at "+quote(path), "pathIs", path)

	return p
}

// AssertTitle fails the test unless the page's title is title.
func (p *Page) AssertTitle(title string) *Page {
	p.t.Helper()
	p.run("have the title "+quote(title), "title", title)

	return p
}

// AssertVisible fails the test unless something on the page matches a CSS selector.
func (p *Page) AssertVisible(selector string) *Page {
	p.t.Helper()
	p.run("show "+quote(selector), "visible", selector)

	return p
}

// AssertMissing fails the test if something on the page matches a CSS selector, unless it's hidden.
func (p *Page) AssertMissing(selector string) *Page {
	p.t.Helper()
	p.run("not show "+quote(selector), "missing", selector)

	return p
}

// AssertCount fails the test unless count things on the page match a CSS selector.
func (p *Page) AssertCount(selector string, count int) *Page {
	p.t.Helper()
	p.run(fmt.Sprintf("show %d of %q", count, selector), "count", selector, count)

	return p
}

// AssertValue fails the test unless a field, named by its label, holds value. For a list, give the
// chosen option's text or its value.
func (p *Page) AssertValue(field, value string) *Page {
	p.t.Helper()
	p.run(fmt.Sprintf("have %q in %q", value, field), "value", field, value)

	return p
}

// AssertChecked fails the test unless a checkbox, radio button, or switch is on.
func (p *Page) AssertChecked(field string) *Page {
	p.t.Helper()
	p.run("have "+quote(field)+" checked", "checked", field, true)

	return p
}

// AssertNotChecked fails the test if a checkbox, radio button, or switch is on.
func (p *Page) AssertNotChecked(field string) *Page {
	p.t.Helper()
	p.run("have "+quote(field)+" unchecked", "checked", field, false)

	return p
}

// AssertEnabled fails the test unless a field or button can be used.
func (p *Page) AssertEnabled(name string) *Page {
	p.t.Helper()
	p.run("have "+quote(name)+" enabled", "enabled", name, true)

	return p
}

// AssertDisabled fails the test if a field or button can be used.
func (p *Page) AssertDisabled(name string) *Page {
	p.t.Helper()
	p.run("have "+quote(name)+" disabled", "enabled", name, false)

	return p
}

// AssertNoJavaScriptErrors fails the test if anything has gone wrong in the page's JavaScript so far.
func (p *Page) AssertNoJavaScriptErrors() *Page {
	p.t.Helper()

	if errors := p.consoleErrors(); len(errors) > 0 {
		p.fail("run without JavaScript errors", errors[0], nil)
	}

	return p
}

// URL returns the address of the page.
func (p *Page) URL() string {
	p.t.Helper()

	var url string
	if err := p.tab.send("url", nil, &url); err != nil {
		p.fail("read the URL", err.Error(), nil)
	}

	return url
}

// Text returns the text that the first element matching a CSS selector shows.
func (p *Page) Text(selector string) string {
	p.t.Helper()

	var text string
	json.Unmarshal(p.run("read "+quote(selector), "text", selector), &text)

	return text
}

// Script runs JavaScript in the page, and returns its value as JSON decodes it:
//
//	page.Script("document.querySelectorAll('li').length") // float64(3)
func (p *Page) Script(javascript string) any {
	p.t.Helper()

	var value any
	if err := p.tab.send("evaluate", map[string]any{"expression": javascript}, &value); err != nil {
		p.fail("run the script", err.Error(), nil)
	}

	return value
}

// Screenshot saves a picture of the page as a PNG at path.
func (p *Page) Screenshot(path string) *Page {
	p.t.Helper()

	absolute, err := filepath.Abs(path)
	if err != nil {
		p.fail("take a screenshot", err.Error(), nil)
	}
	p.do("take a screenshot", "screenshot", map[string]any{"path": absolute})

	return p
}

// do sends the driver a command that isn't about an element.
func (p *Page) do(what, command string, payload map[string]any) {
	p.t.Helper()

	if err := p.tab.send(command, payload, nil); err != nil {
		p.fail(what, err.Error(), nil)
	}
}

// act finds an element, then has the driver act on it with trusted input. It reports whether there
// was anything to do: a box that's already checked isn't clicked.
func (p *Page) act(what, find, command string, payload map[string]any, args ...any) bool {
	p.t.Helper()

	for attempt := 1; ; attempt++ {
		var element *string
		json.Unmarshal(p.run(what, find, args...), &element)
		if element == nil {
			return false
		}

		request := map[string]any{"selector": *element}
		for key, value := range payload {
			request[key] = value
		}
		err := p.tab.send(command, request, nil)
		if err == nil {
			return true
		}
		// The page swapped the element for a new copy just after it was found, so nothing has been
		// done to it yet. Any other error may come after a click, which mustn't happen twice.
		if attempt == 1 && strings.Contains(err.Error(), "Timed out after") {
			continue
		}
		p.fail(what, err.Error(), nil)
	}
}

type answer struct {
	OK      bool            `json:"ok"`
	Value   json.RawMessage `json:"value"`
	Message string          `json:"message"`
	Seen    []string        `json:"seen"`
}

// run asks the page something, and returns its answer. Asking changes nothing, so when the page
// goes away before it answers, the next page is asked instead.
func (p *Page) run(what, action string, args ...any) json.RawMessage {
	p.t.Helper()

	return p.runScript(what, "undefined", action, args...)
}

// runScript also gives the page a JavaScript expression, as a function so that nothing needs eval.
func (p *Page) runScript(what, expression, action string, args ...any) json.RawMessage {
	p.t.Helper()

	if args == nil {
		args = []any{}
	}
	scopes := p.scopes
	if scopes == nil {
		scopes = []string{}
	}

	for deadline := time.Now().Add(p.tab.timeout); ; {
		question, err := json.Marshal(map[string]any{
			"action": action, "args": args, "scopes": scopes, "timeout": max(time.Until(deadline).Milliseconds(), 0),
		})
		if err != nil {
			p.fail(what, err.Error(), nil)
		}

		var reply *answer
		err = p.tab.send("evaluate", map[string]any{"expression": "(" + runtimeJS + ")(" + string(question) + ", () => (" + expression + "))"}, &reply)
		switch {
		case err != nil && navigated(err) && time.Now().Before(deadline):
			time.Sleep(5 * time.Millisecond)
		case err != nil:
			p.fail(what, err.Error(), nil)
		case reply == nil:
			p.fail(what, p.dialog(), nil)
		case !reply.OK:
			p.fail(what, reply.Message, reply.Seen)
		default:
			return reply.Value
		}
	}
}

// navigated reports whether err means that the page went away, rather than that something failed.
func navigated(err error) bool {
	for _, sign := range []string{"Execution context was destroyed", "Cannot find default execution context", "Inspected target navigated or closed", "driver runtime missing"} {
		if strings.Contains(err.Error(), sign) {
			return true
		}
	}

	return false
}

// dialog describes the dialog that's stopping the page from answering.
func (p *Page) dialog() string {
	var dialog struct {
		Type    string `json:"type"`
		Message string `json:"message"`
	}
	p.tab.send("dialog", nil, &dialog)

	return fmt.Sprintf("the page is showing the %s %q: answer it with AcceptDialog, AnswerDialog, or DismissDialog first", dialog.Type, dialog.Message)
}

// consoleErrors returns the page's JavaScript errors so far.
func (p *Page) consoleErrors() []string {
	var logs []logEntry
	p.tab.send("logs", nil, &logs)
	*p.logs = append(*p.logs, logs...)

	var errors []string
	for _, log := range *p.logs {
		// Chrome always asks for an icon, which says nothing about the page.
		if log.Level == "SEVERE" && !strings.Contains(log.Message, "/favicon.ico") {
			errors = append(errors, log.Message)
		}
	}

	return errors
}

// fail stops the test, with everything there is to know about why.
func (p *Page) fail(what, message string, seen []string) {
	p.t.Helper()

	var report strings.Builder
	fmt.Fprintf(&report, "browser: couldn't %s: %s\n", what, message)
	if seen != nil {
		if len(seen) == 0 {
			report.WriteString("\nThere are none on the page.\n")
		} else {
			fmt.Fprintf(&report, "\nThe page has: %s\n", strings.Join(quoteAll(seen), ", "))
		}
	}

	report.WriteString("\n")
	var url string
	if p.tab.send("url", nil, &url) == nil && url != "" {
		fmt.Fprintf(&report, "Page:         %s\n", strings.TrimPrefix(url, p.server.url))
	}
	for _, problem := range p.server.problems() {
		fmt.Fprintf(&report, "Server error: %s\n", problem)
	}
	for _, problem := range p.consoleErrors() {
		fmt.Fprintf(&report, "JavaScript:   %s\n", problem)
	}
	// Chrome can't take a picture behind a dialog: it would wait for someone to answer it. Nor can it
	// of a tab that a script opened another in front of, so it doesn't get long.
	var dialog map[string]any
	path := screenshotPath(p.t.Name())
	if p.tab.send("dialog", nil, &dialog) == nil && dialog == nil && p.tab.sendWithin(5*time.Second, "screenshot", map[string]any{"path": path}, nil) == nil {
		fmt.Fprintf(&report, "Screenshot:   %s\n", path)
	}

	p.t.Fatal(report.String())
}

var unsafeInFileNames = regexp.MustCompile(`[^\w-]+`)

// screenshotPath is where a failed test's picture goes: BROWSER_SCREENSHOTS, or the temporary
// directory, so nothing has to be added to .gitignore.
func screenshotPath(test string) string {
	directory := os.Getenv("BROWSER_SCREENSHOTS")
	if directory == "" {
		directory = filepath.Join(os.TempDir(), "laravel-browser")
	}
	if absolute, err := filepath.Abs(directory); err == nil {
		directory = absolute
	}

	return filepath.Join(directory, strings.Trim(unsafeInFileNames.ReplaceAllString(test, "-"), "-")+".png")
}

func quote(text string) string {
	return fmt.Sprintf("%q", text)
}

func quoteAll(texts []string) []string {
	quoted := make([]string, len(texts))
	for i, text := range texts {
		quoted[i] = quote(text)
	}

	return quoted
}
