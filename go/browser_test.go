package browser_test

import (
	"fmt"
	"net/http"
	"net/http/httptest"
	"os"
	"path/filepath"
	"runtime"
	"strings"
	"sync/atomic"
	"testing"
	"time"

	browser "github.com/jackbayliss/laravel-browser/go"
	"go.laravel.com/db"
	"go.laravel.com/laraveltest"
)

func TestAGuestSignsUp(t *testing.T) {
	t.Parallel()
	client := newClient(t)

	browser.Visit(t, client, "/register").
		Fill("Name", "Taylor Otwell").
		Fill("Email", "taylor@laravel.com").
		Fill("Password", "secret").
		Press("Sign up").
		AssertPathIs("/dashboard").
		AssertTitle("Dashboard").
		AssertSee("Hello, Taylor Otwell").
		Press("Log out").
		AssertPathIs("/").
		Visit("/dashboard").
		AssertPathIs("/register")

	// What the browser did is in the test's own database transaction.
	if count, err := db.Table("users").Where("email", "=", "taylor@laravel.com").Count(client.Context()); err != nil || count != 1 {
		t.Errorf("there are %d users (%v), want 1", count, err)
	}
}

func TestAFormComesBackWithItsErrors(t *testing.T) {
	t.Parallel()

	browser.Visit(t, newClient(t), "/register").
		Press("Sign up").
		AssertPathIs("/register").
		AssertSeeIn("[role=alert]", "The name field is required.")
}

func TestTheBrowserIsLoggedInAsTheClientsUser(t *testing.T) {
	t.Parallel()
	client := newClient(t)
	taylor := User{ID: 1, Name: "Taylor"}

	browser.Visit(t, client.ActingAs(&taylor), "/dashboard").AssertSee("Hello, Taylor")
	browser.Visit(t, client.NewBrowser(), "/dashboard").AssertPathIs("/register")
	browser.Visit(t, client.WithHeader("X-Team", "Laravel"), "/ip").AssertSee("Laravel")
}

func TestTwoBrowsersDontShareASession(t *testing.T) {
	t.Parallel()
	client := newClient(t)

	signUp := func(page *browser.Page, name string) {
		page.Fill("Name", name).Fill("Email", name+"@laravel.com").Fill("Password", "secret").Press("Sign up")
	}
	laptop := browser.Visit(t, client, "/register")
	phone := browser.Visit(t, client.NewBrowser(), "/register")
	signUp(laptop, "Taylor")
	signUp(phone, "Abigail")

	laptop.Refresh().AssertSee("Hello, Taylor")
	phone.Refresh().AssertSee("Hello, Abigail")
}

func TestAPageDrawnByJavaScript(t *testing.T) {
	t.Parallel()
	client := newClient(t)
	if err := db.Table("notes").Insert(client.Context(), db.Values{"body": "From the test"}); err != nil {
		t.Fatal(err)
	}

	browser.Visit(t, client, "/pages/app").
		AssertSee("From the test").
		AssertCount("li", 1).
		Fill("Note", "From the browser").
		Press("Add note").
		AssertSeeIn("ul", "From the browser").
		AssertCount("li", 2).
		Click("About").
		AssertPathIs("/pages/app/about").
		AssertSee("About this app").
		Back().
		AssertSee("From the browser").
		Forward().
		AssertSee("About this app").
		AssertNoJavaScriptErrors()
}

func TestFillingFields(t *testing.T) {
	t.Parallel()

	page := browser.Visit(t, newClient(t), "/pages/fields").
		AssertValue("Email address", "old@example.com").
		Fill("Email address", "new@example.com"). // by a label with a "*" after it
		AssertValue("email", "new@example.com").  // by id
		Fill("Password", "one").                  // not "Confirm password"
		Fill("Confirm password", "two").
		AssertValue("password", "one").
		AssertValue("password_confirmation", "two").
		Fill("Search posts…", "laravel"). // by placeholder
		AssertValue("Search", "laravel"). // by aria-label
		Fill("nickname", "tay").          // by name
		Fill("[name=nickname]", "otwell") // by CSS selector
	page.AssertValue("nickname", "otwell").
		Fill("Bio", "Line one\nLine two").
		AssertValue("Bio", "Line one\nLine two").
		Fill("Born on", "1986-06-01").
		AssertValue("Born on", "1986-06-01").
		Fill("Alarm", "07:30").
		AssertValue("Alarm", "07:30").
		Fill("Volume", "8").
		AssertValue("Volume", "8").
		Fill("Age", "38").
		AssertValue("Age", "38").
		Fill("Notes", "Final").
		AssertValue("Notes", "Final").
		Fill("Email address", "").
		AssertValue("Email address", "").
		Keys("nickname", "!", "{enter}").
		AssertValue("nickname", "otwell!")

	// The page's own listeners heard all of it, as a framework's would.
	for _, event := range []string{"input user_email new@example.com", "input born 1986-06-01", "change volume 8", "input notes Final"} {
		page.AssertSeeIn("#events", event)
	}
}

func TestCheckingAndChoosing(t *testing.T) {
	t.Parallel()

	page := browser.Visit(t, newClient(t), "/pages/fields").
		AssertNotChecked("I agree to the terms").
		Check("I agree to the terms").
		Check("I agree to the terms"). // already checked, so it stays checked
		AssertChecked("I agree to the terms").
		Check("Remember me"). // a hidden input with a drawn box
		AssertChecked("Remember me").
		AssertChecked("Send me updates").
		Uncheck("Send me updates").
		AssertNotChecked("Send me updates").
		Check("Large").
		AssertChecked("Large").
		Check("Small").
		AssertNotChecked("Large").
		Check("Notifications"). // a button that acts as a switch
		AssertChecked("Notifications").
		Select("Country", "Denmark").
		AssertValue("Country", "Denmark"). // not "Country code"
		AssertValue("Country", "dk").
		Select("country", "uk").
		AssertValue("Country", "United Kingdom").
		Select("Skills", "Go").
		Select("Skills", "Rust").
		Select("Plan", "Pro"). // a list made of divs, which opens late
		AssertSeeIn("#plan", "Pro").
		AssertSeeIn("#events", "change terms on=true")

	if skills := page.Script("[...document.querySelector('[name=skills]').selectedOptions].map((o) => o.text).join()"); skills != "Go,Rust" {
		t.Errorf("the skills are %v", skills)
	}
}

// A fieldset turns off everything in it, so each step waits for it to be turned on.
func TestAFieldsetThatsEnabledLate(t *testing.T) {
	t.Parallel()

	for name, test := range map[string]struct {
		step func(page *browser.Page)
		want func(page *browser.Page)
	}{
		"fill":   {func(p *browser.Page) { p.Fill("Coupon", "LARACON") }, func(p *browser.Page) { p.AssertValue("Coupon", "LARACON") }},
		"keys":   {func(p *browser.Page) { p.Keys("Coupon", "LARACON") }, func(p *browser.Page) { p.AssertValue("Coupon", "LARACON") }},
		"select": {func(p *browser.Page) { p.Select("Delivery", "Express") }, func(p *browser.Page) { p.AssertValue("Delivery", "Express") }},
		"check":  {func(p *browser.Page) { p.Check("Gift wrap") }, func(p *browser.Page) { p.AssertChecked("Gift wrap") }},
		"press":  {func(p *browser.Page) { p.Press("Apply") }, func(p *browser.Page) { p.AssertSeeIn("#extras", "Applied") }},
	} {
		t.Run(name, func(t *testing.T) {
			t.Parallel()

			page := browser.Visit(t, newClient(t), "/pages/fields").AssertDisabled("Coupon").Press("Add extras")
			test.step(page)
			test.want(page)
		})
	}
}

func TestAttachingFiles(t *testing.T) {
	t.Parallel()

	browser.Visit(t, newClient(t), "/pages/fields").
		Attach("Avatar", "go.mod"). // a hidden input, as upload buttons have
		AssertSeeIn("#events", "change avatar go.mod").
		Attach("Photos", "go.mod", "go.sum").
		AssertSeeIn("#events", "change photos go.mod,go.sum")
}

func TestPressingAndClicking(t *testing.T) {
	t.Parallel()

	page := browser.Visit(t, newClient(t), "/pages/clicks")
	for _, step := range []struct {
		what string
		do   func()
		said string
	}{
		{"a button whose name a link shares", func() { page.Press("Log in") }, "form login"},
		{"an exact name before a longer one", func() { page.Press("Save") }, "saved"},
		{"part of a name", func() { page.Press("as draft") }, "draft"},
		{"a submit input", func() { page.Press("Send it") }, "sent"},
		{"a name shown in capitals", func() { page.Press("Sign up") }, "shouted"},
		{"a name for screen readers", func() { page.Press("Close") }, "closed"},
		{"an icon's title", func() { page.Press("Find") }, "searched"},
		{"a test marker", func() { page.Press("@archive") }, "archived"},
		{"something that isn't a button", func() { page.Click("A row you can click") }, "row"},
		{"a CSS selector", func() { page.Click("#post-2 button") }, "deleted 2"},
		{"one part of the page", func() { page.Within("#post-2", func(post *browser.Page) { post.Press("Delete") }) }, "deleted 2"},
		{"the first of several", func() { page.Press("Delete") }, "deleted 1"},
		{"one that's below the fold", func() { page.Press("Far below") }, "far"},
		{"one that shows up late", func() { page.Press("Wait for it").Press("Better late") }, "late"},
		{"one that's covered for a while", func() { page.Press("Uncover").Press("Covered") }, "covered"},
		{"one that's moving", func() { page.Press("Slide").Press("Catch me") }, "caught"},
		{"a link to a frame", func() { page.Click("Preview") }, "previewed"},
		{"one that keeps being replaced", func() { page.Press("Churn").Press("Fresh") }, "churned"},
	} {
		t.Log(step.what)
		page.Script("say('')")
		step.do()
		page.AssertSeeIn("#said", step.said)
	}

	page.AssertSee("All posts"). // in capitals on the page
					AssertDontSee("Secret").
					Press("Dismiss").
					AssertDontSee("Going away").
					Click("Log in").
					AssertPathIs("/pages/second?from=nav").
					AssertPathIs("/pages/*").
					AssertVisible("h1").
					AssertMissing("form").
					Back().
					AssertPathIs("/pages/clicks")
}

func TestANewTabOpensInThisOne(t *testing.T) {
	t.Parallel()

	browser.Visit(t, newClient(t), "/pages/clicks").
		Click("Link in a new tab").AssertPathIs("/pages/second?from=link").AssertSee("Second page").
		Visit("/pages/clicks").
		Press("Form in a new tab").AssertPathIs("/pages/second?from=form").AssertSee("Second page").
		Visit("/pages/clicks").
		Press("Button in a new tab").AssertPathIs("/pages/second?from=button").AssertSee("Second page")
}

func TestVisitingAPathWithAURLInIt(t *testing.T) {
	t.Parallel()

	browser.Visit(t, newClient(t), "/pages/second?next=https://laravel.com").
		AssertPathIs("/pages/second?next=https://laravel.com").
		Visit("pages/second?next=https://laravel.com/docs#top").
		AssertPathIs("/pages/second?next=https://laravel.com/docs").
		AssertSee("Second page")
}

// The application's own links start with APP_URL, which nothing answers while it's being tested.
func TestVisitingTheApplicationsOwnLinks(t *testing.T) {
	t.Parallel()

	client := newClient(t, laraveltest.Env(map[string]string{"APP_URL": "https://app.test"}))
	show := client.Route("invitations.show", "invitation", 7)
	accept := client.SignedRoute("invitations.accept", "invitation", 8)

	browser.Visit(t, client, show).
		AssertPathIs("/invitations/7").AssertPathIs(show).
		Visit(client.Route("invitations.show", "invitation", 7, "tab", "team") + "#top").AssertPathIs("/invitations/7?tab=team").
		Visit(accept).
		AssertPathIs("/invitations/8").AssertSee("Invitation 8").
		Visit(accept + "0").
		AssertSee("This link isn't valid")
}

func TestVisitingASectionLoadsThePage(t *testing.T) {
	t.Parallel()

	page := browser.Visit(t, newClient(t), "/pages/clicks#first")
	for what, load := range map[string]func(){
		"a section of this page": func() { page.Visit("/pages/clicks#second") },
		"the same section":       func() { page.Visit("/pages/clicks#second") },
		"a refresh":              func() { page.Visit("/pages/clicks#second").Press("Save").Refresh() },
	} {
		page.Press("Save").AssertSeeIn("#said", "saved")
		load()
		if said := page.Script("document.querySelector('#said').textContent"); said != "" {
			t.Errorf("%s didn't load the page again: it still says %q", what, said)
		}
		if url := page.URL(); !strings.HasSuffix(url, "/pages/clicks#second") {
			t.Errorf("%s went to %s", what, url)
		}
	}
}

// Chrome can't take a picture of a tab that's behind another, and nobody should wait to hear that.
func TestAFailureBehindAnotherWindowIsReportedSoon(t *testing.T) {
	t.Parallel()

	started := time.Now()
	failure := failureOf(t, "/pages/clicks", func(page *browser.Page) {
		page.Press("Open a window").WaitUpTo(100 * time.Millisecond).AssertSee("Welcome back")
	})
	if !strings.Contains(failure, `the page doesn't say "Welcome back"`) {
		t.Errorf("the failure doesn't say what's missing:\n%s", failure)
	}
	if took := time.Since(started); took > 30*time.Second {
		t.Errorf("the failure took %s", took)
	}
}

func TestWaitingLongerForASlowPage(t *testing.T) {
	t.Parallel()

	started := time.Now()
	browser.Visit(t, newClient(t), "/pages/clicks").
		Press("Create report").
		WaitUpTo(time.Minute).
		AssertSeeIn("#said", "report ready")
	if took := time.Since(started); took > 15*time.Second {
		t.Errorf("a minute is the limit, not the wait, but this took %s", took)
	}

	failure := failureOf(t, "/pages/clicks", func(page *browser.Page) {
		page.WaitUpTo(100*time.Millisecond).Press("Create report").AssertSeeIn("#said", "report ready")
	})
	if !strings.Contains(failure, `doesn't say "report ready"`) {
		t.Errorf("a short wait didn't run out:\n%s", failure)
	}
}

func TestWaitingLongerForAPageToLoad(t *testing.T) {
	t.Parallel()

	slow := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		if r.URL.Path == "/image" {
			time.Sleep(6 * time.Second)
			return
		}
		w.Header().Set("Content-Type", "text/html")
		fmt.Fprint(w, `<h1>Worth the wait</h1><img src="/image">`)
	}))
	defer slow.Close()

	browser.Visit(t, newClient(t), "/").WaitUpTo(time.Minute).Visit(slow.URL).AssertSee("Worth the wait")
}

// The server counts what it's sent, so a click that's made twice can't go unseen.
func TestAClickThatTimesOutIsntMadeAgain(t *testing.T) {
	var saves atomic.Int32
	slow := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		form := `<form method="post" action="/"><button>Pay</button></form>`
		w.Header().Set("Content-Type", "text/html")
		switch {
		case r.URL.Path == "/image":
			time.Sleep(8 * time.Second)
		case r.Method == http.MethodPost:
			saves.Add(1)
			fmt.Fprint(w, form+`<img src="/image">`)
		default:
			fmt.Fprint(w, form)
		}
	}))
	defer slow.Close()

	failure := failureOf(t, "/", func(page *browser.Page) { page.Visit(slow.URL).Press("Pay") })
	if !strings.Contains(failure, "timed out waiting for the page to load") {
		t.Errorf("the failure doesn't say that the page was slow:\n%s", failure)
	}
	if saves.Load() != 1 {
		t.Errorf("the form was sent %d times", saves.Load())
	}
}

// The driver hands the same few pages from test to test, and each has to run its scripts.
func TestAPageThatsUsedAgainRunsItsJavaScript(t *testing.T) {
	client := newClient(t)

	for range 25 {
		t.Run("visit", func(t *testing.T) {
			page := browser.Visit(t, client, "/pages/fields")
			if page.Script("document.querySelector('#form').onsubmit === null") != false {
				t.Error("the page loaded without its JavaScript")
			}
		})
	}
}

func TestDialogs(t *testing.T) {
	t.Parallel()

	browser.Visit(t, newClient(t), "/pages/clicks").
		Press("Warn").AcceptDialog().
		Press("Ask").AcceptDialog().AssertSeeIn("#said", "yes").
		Press("Ask").DismissDialog().AssertSeeIn("#said", "no").
		Press("Greet").AnswerDialog("Taylor").AssertSeeIn("#said", "hello Taylor")
}

func TestDevicesAndDarkMode(t *testing.T) {
	t.Parallel()

	page := browser.Visit(t, newClient(t), "/pages/second").AssertSee("light").InDarkMode().Refresh().AssertSee("dark").OnMobile()
	if width := page.Script("innerWidth"); width != 390.0 {
		t.Errorf("a phone is %v wide", width)
	}
	if width := page.Resize(800, 600).Script("innerWidth"); width != 800.0 {
		t.Errorf("the page is %v wide", width)
	}

	// The page is wiped before another test gets it.
	browser.Visit(t, newClient(t), "/pages/second").AssertSee("light")
}

func TestAScreenshotIsSaved(t *testing.T) {
	t.Parallel()

	path := filepath.Join(t.TempDir(), "shots", "home.png")
	browser.Visit(t, newClient(t), "/").Screenshot(path)
	if picture, err := os.ReadFile(path); err != nil || !strings.HasPrefix(string(picture), "\x89PNG") {
		t.Errorf("the screenshot isn't a PNG: %v", err)
	}
}

// A recorder stands in for the test, to see what a failing step reports.
type recorder struct {
	testing.TB
	failure string
}

func (r *recorder) Name() string { return r.TB.Name() }
func (r *recorder) Helper()      {}
func (r *recorder) Fatal(args ...any) {
	r.failure = fmt.Sprint(args...)
	runtime.Goexit()
}
func (r *recorder) Fatalf(format string, args ...any) { r.Fatal(fmt.Sprintf(format, args...)) }

// failureOf runs steps that should stop the test, and returns what they reported.
func failureOf(t *testing.T, path string, steps func(page *browser.Page)) string {
	t.Helper()

	r := &recorder{TB: t}
	client := newClient(t)
	done := make(chan struct{})
	go func() {
		defer close(done)
		steps(browser.Visit(r, client, path))
	}()
	<-done
	if r.failure == "" {
		t.Fatal("the steps passed, but they should have failed")
	}

	return r.failure
}

// Every step fails when it should. A step that can't fail proves nothing.
func TestFailuresSayWhatToDo(t *testing.T) {
	for name, test := range map[string]struct {
		path  string
		steps func(page *browser.Page)
		want  []string
	}{
		"press":                {"/register", func(p *browser.Page) { p.Press("Register") }, []string{`couldn't press "Register": there's no button "Register"`, `The page has: "Sign up"`, "/register", "Screenshot:"}},
		"press a link":         {"/pages/second", func(p *browser.Page) { p.Press("Back to clicks") }, []string{`there's no button`, "There are none on the page."}},
		"press disabled":       {"/pages/fields", func(p *browser.Page) { p.Press("Publish") }, []string{`can't be clicked: it's disabled`}},
		"press covered":        {"/pages/clicks", func(p *browser.Page) { p.Press("Covered") }, []string{`can't be clicked: <div id="overlay"> is covering it`}},
		"press hidden":         {"/pages/clicks", func(p *browser.Page) { p.Press("Secret") }, []string{`there's no button "Secret"`}},
		"click":                {"/pages/second", func(p *browser.Page) { p.Click("Nowhere") }, []string{`there's no link or button "Nowhere"`, `"Back to clicks"`}},
		"fill":                 {"/register", func(p *browser.Page) { p.Fill("Phone", "1") }, []string{`couldn't fill "Phone": there's no field "Phone"`, `The page has: "Name", "Email", "Password"`}},
		"fill disabled":        {"/pages/fields", func(p *browser.Page) { p.Fill("Locked", "1") }, []string{`can't be filled: it's disabled`}},
		"fill read-only":       {"/pages/fields", func(p *browser.Page) { p.Fill("Read only", "1") }, []string{`can't be filled: it's read-only`}},
		"fill a checkbox":      {"/pages/fields", func(p *browser.Page) { p.Fill("I agree to the terms", "1") }, []string{`which is checked rather than filled`}},
		"fill a list":          {"/pages/fields", func(p *browser.Page) { p.Fill("Country", "Denmark") }, []string{`choose an option with select instead`}},
		"fill a file":          {"/pages/fields", func(p *browser.Page) { p.Fill("Avatar", "x") }, []string{"use attach instead"}},
		"fill a bad date":      {"/pages/fields", func(p *browser.Page) { p.Fill("Born on", "June") }, []string{`"June" isn't a date`}},
		"fill in a fieldset":   {"/pages/fields", func(p *browser.Page) { p.Fill("Coupon", "1") }, []string{`the field "Coupon" can't be filled: it's disabled`}},
		"press in a fieldset":  {"/pages/fields", func(p *browser.Page) { p.Press("Apply") }, []string{`the button "Apply" can't be clicked: it's disabled`}},
		"check in a fieldset":  {"/pages/fields", func(p *browser.Page) { p.Check("Gift wrap") }, []string{`"Gift wrap" can't be clicked: it's disabled`}},
		"select in a fieldset": {"/pages/fields", func(p *browser.Page) { p.Select("Delivery", "Express") }, []string{`the list "Delivery" can't be changed: it's disabled`}},
		"select disabled":      {"/pages/fields", func(p *browser.Page) { p.Select("Country", "Atlantis") }, []string{`the option "Atlantis" can't be chosen: it's disabled`}},
		"select nothing":       {"/pages/fields", func(p *browser.Page) { p.Select("City", "Aarhus") }, []string{`there's no list "City"`, `The page has: "Country", "Skills"`}},
		"uncheck":              {"/pages/fields", func(p *browser.Page) { p.Uncheck("Nothing") }, []string{`there's no checkbox, radio or switch "Nothing"`}},
		"uncheck a radio":      {"/pages/fields", func(p *browser.Page) { p.Check("Large").Uncheck("Large") }, []string{`"Large" is a radio button, so check another one instead`}},
		"keys":                 {"/pages/fields", func(p *browser.Page) { p.Keys("Nothing", "1") }, []string{`there's no element "Nothing"`, `"Email address"`}},
		"keys disabled":        {"/pages/fields", func(p *browser.Page) { p.Keys("Locked", "1") }, []string{`"Locked" can't be typed into: it's disabled`}},
		"attach disabled":      {"/pages/fields", func(p *browser.Page) { p.Attach("Contract", "go.mod") }, []string{`the file field "Contract" can't be used: it's disabled`}},
		"attach a folder":      {"/pages/fields", func(p *browser.Page) { p.Attach("Avatar", ".") }, []string{"there's no file at"}},
		"a bad within":         {"/", func(p *browser.Page) { p.Within("h1[", func(*browser.Page) {}) }, []string{`"h1[" isn't a CSS selector`}},
		"a bad see in":         {"/", func(p *browser.Page) { p.AssertSeeIn("h1[", "Welcome") }, []string{`"h1[" isn't a CSS selector`}},
		"a bad text":           {"/", func(p *browser.Page) { p.Text("h1[") }, []string{`"h1[" isn't a CSS selector`}},
		"text":                 {"/", func(p *browser.Page) { p.Text("h2") }, []string{`"h2" isn't on the page`}},
		"enabled nothing":      {"/register", func(p *browser.Page) { p.AssertEnabled("Register") }, []string{`there's no field or button "Register"`, `"Name", "Email", "Password", "Sign up"`}},
		"check":                {"/pages/fields", func(p *browser.Page) { p.Check("Nothing") }, []string{`there's no checkbox, radio or switch "Nothing"`, `"I agree to the terms"`}},
		"select":               {"/pages/fields", func(p *browser.Page) { p.Select("Country", "Narnia") }, []string{`has no option "Narnia"`, `"Denmark"`}},
		"select in divs":       {"/pages/fields", func(p *browser.Page) { p.Select("Plan", "Gold") }, []string{`there's no option "Gold"`, `"Pro Max"`}},
		"attach":               {"/pages/fields", func(p *browser.Page) { p.Attach("Avatar", "missing.png") }, []string{"there's no file at", "missing.png"}},
		"within":               {"/pages/clicks", func(p *browser.Page) { p.Within("#post-9", func(*browser.Page) {}) }, []string{`"#post-9" isn't on the page`}},
		"see":                  {"/", func(p *browser.Page) { p.AssertSee("Goodbye") }, []string{`the page doesn't say "Goodbye"`, "It says: Welcome"}},
		"see hidden":           {"/pages/clicks", func(p *browser.Page) { p.AssertSee("Secret") }, []string{`the page doesn't say "Secret"`}},
		"see elsewhere":        {"/pages/clicks", func(p *browser.Page) { p.Within("#post-1", func(p *browser.Page) { p.AssertSee("Second post") }) }, []string{`It says: First post Delete`}},
		"don't see":            {"/", func(p *browser.Page) { p.AssertDontSee("Welcome") }, []string{`the page says "Welcome"`}},
		"see in":               {"/", func(p *browser.Page) { p.AssertSeeIn("h1", "Bye") }, []string{`"h1" doesn't say "Bye"`}},
		"path":                 {"/", func(p *browser.Page) { p.AssertPathIs("/home") }, []string{`the page is "/", not "/home"`}},
		"title":                {"/", func(p *browser.Page) { p.AssertTitle("Away") }, []string{`the title is "Home", not "Away"`}},
		"visible":              {"/", func(p *browser.Page) { p.AssertVisible("h2") }, []string{`"h2" isn't on the page`}},
		"missing":              {"/", func(p *browser.Page) { p.AssertMissing("h1") }, []string{`"h1" is on the page`}},
		"a bad selector":       {"/", func(p *browser.Page) { p.AssertMissing("h1[") }, []string{`"h1[" isn't a CSS selector`}},
		"count":                {"/pages/clicks", func(p *browser.Page) { p.AssertCount(".card", 3) }, []string{`there are 2 of ".card" on the page, not 3`}},
		"value":                {"/pages/fields", func(p *browser.Page) { p.AssertValue("Locked", "yes") }, []string{`has "no", not "yes"`}},
		"checked":              {"/pages/fields", func(p *browser.Page) { p.AssertChecked("I agree to the terms") }, []string{`is not checked`}},
		"not checked":          {"/pages/fields", func(p *browser.Page) { p.AssertNotChecked("Send me updates") }, []string{`is checked`}},
		"enabled":              {"/pages/fields", func(p *browser.Page) { p.AssertEnabled("Publish") }, []string{`"Publish" is disabled`}},
		"disabled":             {"/pages/fields", func(p *browser.Page) { p.AssertDisabled("Save") }, []string{`"Save" is enabled`}},
		"a server error":       {"/broken", func(p *browser.Page) { p.AssertSee("Printed") }, []string{"Server error: GET /broken: the printer is on fire"}},
		"JavaScript":           {"/pages/clicks", func(p *browser.Page) { p.Press("Break").AssertNoJavaScriptErrors() }, []string{"nothing is not defined"}},
		"an open dialog":       {"/pages/clicks", func(p *browser.Page) { p.Press("Ask").AssertSee("All") }, []string{`the page is showing the confirm "Sure?"`, "AcceptDialog"}},
		"double click":         {"/pages/coverage", func(p *browser.Page) { p.WaitUpTo(time.Second).DoubleClick("Nope") }, []string{`there's no link or button "Nope"`}},
		"right click":          {"/pages/coverage", func(p *browser.Page) { p.WaitUpTo(time.Second).RightClick("Nope") }, []string{`couldn't right click "Nope"`}},
		"hover":                {"/pages/coverage", func(p *browser.Page) { p.WaitUpTo(time.Second).Hover("Nope") }, []string{`couldn't hover over "Nope"`}},
		"drag":                 {"/pages/coverage", func(p *browser.Page) { p.WaitUpTo(time.Second).Drag("#card", "#nope") }, []string{`couldn't drag "#card" to "#nope"`}},
		"drag by":              {"/pages/coverage", func(p *browser.Page) { p.WaitUpTo(time.Second).DragBy("#nope", 1, 1) }, []string{`couldn't drag "#nope"`}},
		"clear":                {"/pages/coverage", func(p *browser.Page) { p.WaitUpTo(time.Second).Clear("Nope") }, []string{`there's no field "Nope"`}},
		"scroll to":            {"/pages/coverage", func(p *browser.Page) { p.WaitUpTo(time.Second).ScrollTo("Nope") }, []string{`there's no element "Nope"`}},
		"dont see in":          {"/pages/coverage", func(p *browser.Page) { p.WaitUpTo(time.Second).AssertDontSeeIn(".docs", "Docs") }, []string{`".docs" says "Docs"`}},
		"see anything in":      {"/pages/coverage", func(p *browser.Page) { p.WaitUpTo(time.Second).AssertSeeAnythingIn("#empty") }, []string{`"#empty" says nothing`}},
		"see nothing in":       {"/pages/coverage", func(p *browser.Page) { p.WaitUpTo(time.Second).AssertSeeNothingIn(".docs") }, []string{`".docs" says "Docs"`}},
		"see link":             {"/pages/coverage", func(p *browser.Page) { p.WaitUpTo(time.Second).AssertSeeLink("Pricing") }, []string{`there's no link "Pricing"`}},
		"dont see link":        {"/pages/coverage", func(p *browser.Page) { p.WaitUpTo(time.Second).AssertDontSeeLink("Docs") }, []string{`there's a link "Docs"`}},
		"path is not":          {"/pages/coverage", func(p *browser.Page) { p.WaitUpTo(time.Second).AssertPathIsNot("/pages/coverage") }, []string{`the path is "/pages/coverage"`}},
		"path begins":          {"/pages/coverage", func(p *browser.Page) { p.WaitUpTo(time.Second).AssertPathBeginsWith("/x") }, []string{`should begin with "/x"`}},
		"path ends":            {"/pages/coverage", func(p *browser.Page) { p.WaitUpTo(time.Second).AssertPathEndsWith("x") }, []string{`should end with "x"`}},
		"path contains":        {"/pages/coverage", func(p *browser.Page) { p.WaitUpTo(time.Second).AssertPathContains("zzz") }, []string{`should contain "zzz"`}},
		"url":                  {"/pages/coverage", func(p *browser.Page) { p.WaitUpTo(time.Second).AssertURLIs("/elsewhere") }, []string{`couldn't be at "/elsewhere"`}},
		"fragment":             {"/pages/coverage", func(p *browser.Page) { p.WaitUpTo(time.Second).AssertFragmentIs("x") }, []string{`should be "x"`}},
		"fragment is not":      {"/pages/coverage", func(p *browser.Page) { p.WaitUpTo(time.Second).AssertFragmentIsNot("") }, []string{`the fragment is ""`}},
		"fragment begins":      {"/pages/coverage", func(p *browser.Page) { p.WaitUpTo(time.Second).AssertFragmentBeginsWith("x") }, []string{`should begin with "x"`}},
		"title contains":       {"/pages/coverage", func(p *browser.Page) { p.WaitUpTo(time.Second).AssertTitleContains("zzz") }, []string{`the title is "Coverage page"`}},
		"query has":            {"/pages/coverage", func(p *browser.Page) { p.WaitUpTo(time.Second).AssertQueryStringPresent("page") }, []string{`the query string doesn't have "page"`}},
		"query missing": {"/pages/coverage", func(p *browser.Page) {
			p.WaitUpTo(time.Second).Visit("/pages/coverage?page=2").AssertQueryStringMissing("page")
		}, []string{`the query string has "page"`}},
		"attribute":          {"/pages/coverage", func(p *browser.Page) { p.WaitUpTo(time.Second).AssertAttribute(".docs", "href", "/x") }, []string{`is "/pages/second"`}},
		"attribute contains": {"/pages/coverage", func(p *browser.Page) { p.WaitUpTo(time.Second).AssertAttributeContains(".docs", "rel", "zzz") }, []string{`is "help noopener"`}},
		"attribute lacks":    {"/pages/coverage", func(p *browser.Page) { p.WaitUpTo(time.Second).AssertAttributeDoesntContain(".docs", "rel", "help") }, []string{`is "help noopener"`}},
		"attribute missing":  {"/pages/coverage", func(p *browser.Page) { p.WaitUpTo(time.Second).AssertAttributeMissing(".docs", "href") }, []string{`has the attribute "href"`}},
		"aria":               {"/pages/coverage", func(p *browser.Page) { p.WaitUpTo(time.Second).AssertAriaAttribute(".docs", "current", "page") }, []string{`has no attribute "aria-current"`}},
		"data":               {"/pages/coverage", func(p *browser.Page) { p.WaitUpTo(time.Second).AssertDataAttribute(".nope", "kind", "guide") }, []string{`".nope" isn't on the page`}},
		"present":            {"/pages/coverage", func(p *browser.Page) { p.WaitUpTo(time.Second).AssertPresent("#nope") }, []string{`"#nope" isn't on the page`}},
		"not present":        {"/pages/coverage", func(p *browser.Page) { p.WaitUpTo(time.Second).AssertNotPresent("#hidden") }, []string{`"#hidden" is on the page`}},
		"focused":            {"/pages/coverage", func(p *browser.Page) { p.WaitUpTo(time.Second).AssertFocused("Name") }, []string{`"Name" doesn't have the focus`}},
		"not focused":        {"/pages/coverage", func(p *browser.Page) { p.WaitUpTo(time.Second).Click("Name").AssertNotFocused("Name") }, []string{`"Name" has the focus`}},
		"selected":           {"/pages/coverage", func(p *browser.Page) { p.WaitUpTo(time.Second).AssertSelected("Colour", "Red") }, []string{`doesn't have "Red" selected`}},
		"not selected":       {"/pages/coverage", func(p *browser.Page) { p.WaitUpTo(time.Second).AssertNotSelected("Colour", "Green") }, []string{`has "Green" selected`}},
		"value is not":       {"/pages/coverage", func(p *browser.Page) { p.WaitUpTo(time.Second).AssertValueIsNot("Name", "Taylor") }, []string{`the field "Name" has "Taylor"`}},
		"indeterminate":      {"/pages/coverage", func(p *browser.Page) { p.WaitUpTo(time.Second).AssertIndeterminate("Colour") }, []string{`there's no field "Colour"`}},
		"source has":         {"/pages/coverage", func(p *browser.Page) { p.WaitUpTo(time.Second).AssertSourceHas("data-nothing") }, []string{`the page's HTML doesn't have "data-nothing"`}},
		"source missing":     {"/pages/coverage", func(p *browser.Page) { p.WaitUpTo(time.Second).AssertSourceMissing("data-kind") }, []string{`the page's HTML has "data-kind"`}},
		"script":             {"/pages/coverage", func(p *browser.Page) { p.WaitUpTo(time.Second).AssertScript("1 + 1", 3) }, []string{`the script returned 2, not 3`}},
		"broken image":       {"/pages/coverage", func(p *browser.Page) { p.WaitUpTo(time.Second).Press("Break an image").AssertNoBrokenImages() }, []string{`the image "/nowhere.png" didn't load`}},
		"console logs":       {"/pages/coverage", func(p *browser.Page) { p.WaitUpTo(time.Second).Press("Log").AssertNoConsoleLogs() }, []string{`chatty`}},
		"no smoke":           {"/pages/coverage", func(p *browser.Page) { p.WaitUpTo(time.Second).Press("Log").AssertNoSmoke() }, []string{`chatty`}},
		"dialog":             {"/pages/coverage", func(p *browser.Page) { p.WaitUpTo(time.Second).AssertDialogOpened("Later") }, []string{`no dialog opened`}},
		"another dialog":     {"/pages/coverage", func(p *browser.Page) { p.WaitUpTo(time.Second).Press("Warn soon").AssertDialogOpened("Sooner") }, []string{`the dialog says "Later"`}},
		"read value":         {"/pages/coverage", func(p *browser.Page) { p.WaitUpTo(time.Second).Value("Nope") }, []string{`there's no field "Nope"`}},
		"read attribute":     {"/pages/coverage", func(p *browser.Page) { p.WaitUpTo(time.Second).Attribute("#nope", "id") }, []string{`"#nope" isn't on the page`}},
		"cookie":             {"/pages/coverage", func(p *browser.Page) { p.WaitUpTo(time.Second).AssertHasCookie("nope") }, []string{`there's no cookie "nope"`}},
		"cookie missing": {"/pages/coverage", func(p *browser.Page) {
			p.WaitUpTo(time.Second).SetCookie("flavour", "oat").AssertCookieMissing("flavour")
		}, []string{`there's a cookie "flavour"`}},
		"hold key":      {"/pages/coverage", func(p *browser.Page) { p.WaitUpTo(time.Second).HoldKey("super") }, []string{`there's no key to hold called "super"`}},
		"frame":         {"/pages/coverage", func(p *browser.Page) { p.WaitUpTo(time.Second).WithinFrame("#nope", func(*browser.Page) {}) }, []string{`there's no frame "#nope"`}},
		"timezone":      {"/pages/coverage", func(p *browser.Page) { p.WaitUpTo(time.Second).Timezone("Nowhere/Here") }, []string{`couldn't use the time zone "Nowhere/Here"`}},
		"accessibility": {"/pages/accessible", func(p *browser.Page) { p.Press("Spoil it").AssertNoAccessibilityIssues() }, []string{"pass the accessibility checks", "label"}},
		"screenshot": {"/pages/accessible", func(p *browser.Page) {
			picture := filepath.Join(os.TempDir(), "laravel-browser-failure.png")
			p.WaitUpTo(time.Second).Screenshot(picture).Press("Spoil it").AssertScreenshotMatches(picture)
		}, []string{"pixels are different", "-actual.png"}},
		"popup":            {"/pages/coverage", func(p *browser.Page) { p.WaitUpTo(time.Second).WithinPopup(func(*browser.Page) {}) }, []string{`couldn't look within the popup`, `didn't open a window or tab`}},
		"a missing script": {"/", func(p *browser.Page) { p.Script("nope()") }, []string{"nope is not defined"}},
	} {
		t.Run(name, func(t *testing.T) {
			t.Parallel()

			failure := failureOf(t, test.path, test.steps)
			for _, want := range test.want {
				if !strings.Contains(failure, want) {
					t.Errorf("the failure doesn't say %q:\n%s", want, failure)
				}
			}
		})
	}
}

// Each language packages only its own directory, so each has a copy of the script.
func TestGoAndRustFindThingsTheSameWay(t *testing.T) {
	goCopy, err := os.ReadFile("page.js")
	if err != nil {
		t.Fatal(err)
	}
	rustCopy, err := os.ReadFile("../rust/src/page.js")
	if err != nil {
		t.Fatal(err)
	}
	if string(goCopy) != string(rustCopy) {
		t.Error("go/page.js and rust/src/page.js differ: copy the one you changed over the other")
	}
}

func TestStepsDontWaitLongerThanTheyNeed(t *testing.T) {
	page := browser.Visit(t, newClient(t), "/pages/clicks")

	started := time.Now()
	for range 50 {
		page.Press("Save").AssertSeeIn("#said", "saved")
	}
	if each := time.Since(started) / 50; each > 100*time.Millisecond {
		t.Errorf("a press and an assertion took %s", each)
	} else {
		t.Logf("a press and an assertion took %s", each)
	}
}
