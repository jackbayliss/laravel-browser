# Laravel Browser for Go

Write end-to-end tests for your [Laravel for Go](https://laravel.com/go/docs) app that run in real Chrome and read like plain English. If you've used Laravel Dusk or Pest's browser testing in PHP, you'll feel at home.

```go
func TestGuestsCanSignUp(t *testing.T) {
	client := tests.New(t)

	browser.Visit(t, client, "/register").
		Fill("Name", "Taylor Otwell").
		Fill("Email", "taylor@laravel.com").
		Press("Sign up").
		AssertSee("Welcome, Taylor")
}
```

That's the whole test. You don't start a server, install ChromeDriver, or write a config file.

- **Tests what your users see.** Inertia pages in React, Vue, or Svelte work just like server-rendered views, JavaScript and all.
- **No sleeps.** Every step waits for the page to be ready, then carries on straight away.
- **Feels like any other Laravel test.** Factories, fakes, `ActingAs`, and database refreshing all work as they normally do.
- **Failures you can fix.** You see what went wrong, what was on the page instead, and a screenshot.

Behind the scenes, [browser-driver](https://github.com/jackbayliss/browser-driver) controls Chrome. It's a small Rust program that runs Laravel Dusk and Pest browser tests too.

> Laravel Browser is a community package. It isn't made or endorsed by Laravel.

## Getting started

You'll need Google Chrome, and Go 1.27 or newer. There's nothing to configure: install it, write a test, and run it. Using Docker? [Pull the image](#docker) instead of installing Chrome.

Install the package:

```shell
go get github.com/jackbayliss/laravel-browser/go
```

Then create `tests/feature/browser_test.go`, and run `go test ./...`:

```go
package feature_test

import (
	"testing"

	browser "github.com/jackbayliss/laravel-browser/go"

	"app/tests"
)

func TestTheWelcomePage(t *testing.T) {
	client := tests.New(t)

	browser.Visit(t, client, "/").AssertSee("Let's get started")
}
```

The first run downloads browser-driver for you, so it takes a little longer.

Does your app use Vite? Run `npm run build` first, so there are assets for the browser to load.

## Which version to install

The command above installs the newest version, which is for the newest Laravel for Go. If your app is on an older one, pick the version that matches:

| Your Laravel for Go | Laravel Browser | Install it with |
| --- | --- | --- |
| 0.7 | 0.4 | `go get github.com/jackbayliss/laravel-browser/go` |
| 0.4 | 0.3 | `go get github.com/jackbayliss/laravel-browser/go@v0.3.0` |
| 0.3 | 0.2 | `go get github.com/jackbayliss/laravel-browser/go@v0.2.1` |

Versions follow [semantic versioning](https://semver.org). Until 1.0, a new minor version, such as 0.4.0, can have breaking changes, and a patch, such as 0.3.1, never does. Each one's changes are on the [releases page](https://github.com/jackbayliss/laravel-browser/releases).

## Finding fields, buttons, and links

Write what you see. If the label says "Email address", that's the name of the field. If the button says "Sign up", press "Sign up":

```go
page.Fill("Email address", "taylor@laravel.com").Press("Sign up")
```

Your tests keep working when the HTML changes, and they fail when a label goes missing, which your users would notice too.

Sometimes there's nothing to read, like a button that's only an icon. Give it a `data-test` attribute and put an `@` in front of its name:

```html
<button data-test="archive"><svg>…</svg></button>
```

```go
page.Press("@archive")
```

`dusk` and `data-testid` attributes work as well. So do placeholders, `name` and `id` attributes, and CSS selectors such as `"#archive"`.

Got a "Save" button next to "Save as draft"? `Press("Save")` presses "Save", because an exact match always wins. And when every post has its own "Delete" button, say which post you mean:

```go
page.Within("#post-7", func(post *browser.Page) {
	post.Press("Delete")
})
```

## Testing as a logged-in user

Skip the login form and start as any user you like:

```go
browser.Visit(t, client.ActingAs(&user), "/dashboard").AssertSee("Hello, Taylor")
```

## Visiting named routes

Got a route's URL already? Visit it as it is, even a signed one:

```go
post := client.Create(factories.Post)

browser.Visit(t, client, client.Route("posts.show", "post", &post)).AssertSee(post.Title)
```

## Testing Inertia and JavaScript pages

There's nothing special to do. Buttons that appear late or start out disabled, pages that change without reloading, and lists that fill in after a request are all waited for, for up to five seconds. You never have to guess how long to sleep.

Waiting on something slower, like a report or an AI response? Give it more time:

```go
page.Press("Create report").WaitUpTo(time.Minute).AssertSee("Your report is ready")
```

That's a limit, not a delay. If the report is ready in two seconds, your test carries on after two seconds.

To catch broken JavaScript, end your test with `AssertNoJavaScriptErrors()`.

## Checking the database

The browser opens the same app your test is using, inside the same database transaction. Create a post with a factory and it's on the page. Save a form in the browser and your test can look up the row. It's all rolled back when the test ends.

## When a test fails

You'll get a message you can act on:

```
browser: couldn't press "Register": there's no button "Register"

The page has: "Sign up"

Page:         /register
Screenshot:   /tmp/laravel-browser/TestGuestsCanSignUp.png
```

If your app returned an error, or the page's JavaScript broke, that's in there too. To keep the screenshots somewhere else, such as for your CI to upload, set `BROWSER_SCREENSHOTS` to a folder.

Want to watch it happen? Set `HEADED=1` and Chrome opens on your screen, slowed down enough to follow ([in Docker too](#watching-tests-in-docker)):

```shell
HEADED=1 go test ./tests/feature -run GuestsCanSignUp
```

## Everything you can do

### Actions

| Step | What it does |
| --- | --- |
| `Visit("/posts")` | Opens a page |
| `Press("Save")` | Presses a button |
| `Click("Read more")` | Clicks a link, or anything else |
| `Fill("Title", "Hello")` | Fills in a field |
| `Keys("Search", "go", "{enter}")` | Types one key at a time |
| `Check("Remember me")` | Ticks a checkbox, flips a switch on, or picks a radio button |
| `Uncheck("Remember me")` | Unticks a checkbox, or flips a switch off. For a radio button, check another one |
| `Select("Country", "Denmark")` | Picks from a dropdown |
| `Attach("Avatar", "me.png")` | Uploads a file |
| `Attach("Photos", "a.png", "b.png")` | Uploads several files |
| `Within("#post-7", …)` | Works inside one part of the page |
| `DoubleClick("Edit")` | Clicks twice |
| `RightClick("File")` | Opens a context menu |
| `Hover("Account")` | Puts the mouse over something |
| `Drag("#card", "#done")` | Drags one thing onto another |
| `DragBy("#handle", 30, 0)` | Drags something across and down by pixels |
| `Clear("Title")` | Empties a field |
| `ScrollTo("Comments")` | Scrolls to something |
| `Offline()` `Online()` | Cuts the network, or brings it back |
| `SetCookie("theme", "dark")` | Gives the browser a cookie |
| `On(browser.IPhone15)` | Shows the page as that phone or tablet would |
| `Locale("da-DK")` | Sets the language and region |
| `Timezone("Asia/Tokyo")` | Sets the time zone |
| `Geolocation(55.5, 12.5)` | Puts the browser somewhere |
| `UserAgent("Bot")` | Changes what the browser says it is |
| `HoldKey("shift")` `ReleaseKey("shift")` | Holds a key down for the clicks in between |
| `WithinFrame("#payment", …)` | Works inside an iframe |
| `WithinPopup(…)` | Works in a window or tab the page opened |
| `WaitUpTo(time.Minute)` | Gives the next steps longer than five seconds |
| `Back()` `Forward()` `Refresh()` | Uses the browser's own buttons |
| `AcceptDialog()` `DismissDialog()` | Clicks OK or Cancel on an alert |
| `AnswerDialog("Taylor")` | Answers a prompt |
| `OnMobile()` `Resize(800, 600)` | Tests on a phone, or any other size |
| `InDarkMode()` | Tests in dark mode |
| `Screenshot("page.png")` | Takes a screenshot |

### Assertions

| Assertion | What it checks |
| --- | --- |
| `AssertSee("Saved")` | The text is on the page |
| `AssertDontSee("Saved")` | The text isn't on the page |
| `AssertSeeIn("h1", "Posts")` | The text is in one part of the page |
| `AssertPathIs("/posts/*")` | You're on the right page |
| `AssertTitle("Posts")` | The page has this title |
| `AssertValue("Title", "Hello")` | A field has this value |
| `AssertChecked("Draft")` | A checkbox, radio button, or switch is on |
| `AssertNotChecked("Draft")` | It's off |
| `AssertEnabled("Save")` | A button or field can be used |
| `AssertDisabled("Save")` | It can't |
| `AssertVisible(".card")` | Something matches a CSS selector |
| `AssertMissing(".card")` | Nothing does, or it's hidden |
| `AssertCount("li", 3)` | How many there are |
| `AssertDontSeeIn("h1", "Draft")` | The text isn't in one part of the page |
| `AssertSeeAnythingIn("#total")` | That part says something |
| `AssertSeeNothingIn("#total")` | That part says nothing |
| `AssertSeeLink("Docs")` | There is a link with this name |
| `AssertDontSeeLink("Admin")` | There isn't |
| `AssertPathIsNot("/login")` | You're not on that page |
| `AssertPathBeginsWith("/posts")` | How the path begins |
| `AssertPathEndsWith("/edit")` | How it ends |
| `AssertPathContains("posts")` | What it contains |
| `AssertURLIs("/posts?page=2")` | The whole address |
| `AssertQueryStringHas("page", "2")` | The query string has this value |
| `AssertQueryStringPresent("page")` | It has this name |
| `AssertQueryStringMissing("page")` | It doesn't |
| `AssertFragmentIs("comments")` | The part after `#` |
| `AssertFragmentIsNot("top")` | It's something else |
| `AssertFragmentBeginsWith("comment-")` | How it begins |
| `AssertTitleContains("Posts")` | The title contains this |
| `AssertAttribute("a", "href", "/posts")` | An attribute has this value |
| `AssertAttributeContains("a", "rel", "help")` | An attribute contains this |
| `AssertAttributeDoesntContain("a", "rel", "help")` | It doesn't |
| `AssertAttributeMissing("a", "target")` | There's no such attribute |
| `AssertAriaAttribute("a", "label", "Docs")` | An `aria-` attribute |
| `AssertDataAttribute("a", "kind", "guide")` | A `data-` attribute |
| `AssertPresent("#modal")` | Something is on the page, even if it's hidden |
| `AssertNotPresent("#modal")` | It isn't there at all |
| `AssertFocused("Title")` | A field has the focus |
| `AssertNotFocused("Title")` | It doesn't |
| `AssertSelected("Country", "Denmark")` | An option is chosen |
| `AssertNotSelected("Country", "Denmark")` | It isn't |
| `AssertValueIsNot("Title", "Hello")` | A field has something else |
| `AssertIndeterminate("Select all")` | A checkbox is neither on nor off |
| `AssertSourceHas("<h1>")` | The HTML has this |
| `AssertSourceMissing("<h1>")` | It doesn't |
| `AssertScript("document.title", "Posts")` | A JavaScript expression comes to be this |
| `AssertDialogOpened("Sure?")` | A dialog opens with this message |
| `AssertNoBrokenImages()` | Every picture loaded |
| `AssertNoConsoleLogs()` | Nothing was written to the console |
| `AssertNoSmoke()` | No console logs or JavaScript errors |
| `AssertHasCookie("theme")` | The browser has a cookie |
| `AssertCookieMissing("theme")` | It doesn't |
| `AssertNoAccessibilityIssues()` | No serious accessibility problems |
| `AssertScreenshotMatches("testdata/home.png")` | The page looks like the saved picture |
| `AssertNoJavaScriptErrors()` | The page's JavaScript is healthy |

Need something that isn't here? `Text`, `Value`, `Attribute`, `Title`, `Content`, `URL`, and `Script` give you the value, so you can check it however you like.

Go can set the browser up before the first page is loaded, with `Open`:

```go
browser.Open(t, client).Locale("da-DK").On(browser.IPhone15).Visit("/")
```

## GitHub Actions

GitHub's runners already have Chrome, so your browser tests run with the rest of your suite. Build your assets first, so the pages have their JavaScript:

```yaml
name: Tests

on: [push, pull_request]

jobs:
  tests:
    runs-on: ubuntu-latest

    services:
      postgres:
        image: postgres:18
        env:
          POSTGRES_PASSWORD: password
          POSTGRES_DB: laravel
        ports: ['5432:5432']
        options: --health-cmd pg_isready --health-interval 5s --health-timeout 5s --health-retries 10

    env:
      DATABASE_URL: postgres://postgres:password@127.0.0.1:5432/laravel
      BROWSER_SCREENSHOTS: ${{ github.workspace }}/screenshots

    steps:
      - uses: actions/checkout@v7

      - uses: actions/setup-go@v7
        with:
          go-version-file: go.mod

      - uses: actions/setup-node@v7
        with:
          node-version: 24
          cache: npm

      - run: npm ci

      - run: npm run build

      - run: go test ./...

      - uses: actions/upload-artifact@v7
        if: failure()
        with:
          name: screenshots
          path: screenshots
          if-no-files-found: ignore
```

Using SQLite? Leave out `services` and `DATABASE_URL`. When a test fails, its screenshot is in the run's artifacts.

## Docker

Pull the [browser-driver](https://github.com/jackbayliss/browser-driver#docker) image, and tell your tests where it is. It has Chrome in it, so your app's own image doesn't need a browser:

```yaml
services:
  app:
    # ...
    environment:
      BROWSER_DRIVER_URL: browser:9222

  browser:
    image: ghcr.io/jackbayliss/browser-driver
    ports:
      - '127.0.0.1:6080:6080'
```

Then run your tests as usual:

```shell
docker compose exec app go test ./...
```

### Watching tests in Docker

Tests run without a window unless you ask for one. To watch, open [localhost:6080](http://localhost:6080), and run a test with `HEADED=1`:

```shell
docker compose exec -e HEADED=1 app go test ./tests/feature -run GuestsCanSignUp
```

The browser appears in the page you opened, slowed down enough to follow. To use a VNC app instead, publish port `5900`.

## Working with AI agents

Give your agent the skill for browser tests. It covers writing them, running them, and what to do when one fails:

```shell
curl -fsSL --create-dirs -o .agents/skills/testing-in-a-browser/SKILL.md https://raw.githubusercontent.com/jackbayliss/laravel-browser/main/go/skills/testing-in-a-browser/SKILL.md
```

Then list it under "Skills" in your app's `AGENTS.md`:

```markdown
- `testing-in-a-browser` — Writing, running, and debugging browser tests, locally and in GitHub Actions.
```

## Configuration

You don't need any of these. They're environment variables, and aren't read from `.env`:

| Variable | What it does |
| --- | --- |
| `HEADED=1` | Shows the browser, slowed down enough to follow. [In Docker too](#watching-tests-in-docker) |
| `BROWSER_SCREENSHOTS` | The folder for screenshots of failed tests, rather than `laravel-browser` in your temporary folder |
| `BROWSER_DRIVER_URL` | Where the [Docker image](#docker) is running, such as `browser:9222`, to use its Chrome |
| `BROWSER_DRIVER_CHROME` | The Chrome or Chromium to run, when it isn't found for you |
| `BROWSER_DRIVER_CHROME_ARGS` | Extra Chrome flags, separated by spaces |
| `BROWSER_DRIVER_WINDOW` | The size of the window, such as `1280,720` |
| `BROWSER_DRIVER_ANIMATION_SPEED` | How many times faster to play CSS animations, such as `10` |
| `BROWSER_DRIVER_BINARY` | A browser-driver you downloaded yourself, for a machine that can't reach GitHub |
| `BROWSER_DRIVER_CACHE` | Where the downloaded browser-driver is kept |
| `BROWSER_DRIVER_DOWNLOAD_URL` | A mirror to download browser-driver from |

## Frequently asked questions

### Can I use Laravel Dusk with Laravel for Go?

No, Laravel Dusk is a PHP package. Laravel Browser gives you the same kind of browser tests, written in Go, right next to the rest of your test suite.

### Can I use this with Laravel for PHP?

You don't need to. [browser-driver](https://github.com/jackbayliss/browser-driver) has its own PHP package, which runs the Laravel Dusk and Pest browser tests you already have.

### Do I need Playwright, Selenium, or ChromeDriver?

No. All you need is Google Chrome. There's no Node.js test runner, no Selenium server, and no ChromeDriver version to keep in step with your browser.

### Can I test Inertia apps built with React, Vue, or Svelte?

Yes. Your tests run in real Chrome, so the JavaScript runs exactly as it does for your users.

### Does it work in GitHub Actions?

Yes, on Ubuntu, Windows, and macOS runners. See [GitHub Actions](#github-actions) for a workflow to copy.

## Good to know

- **Server-sent events** reach the browser all at once when the response finishes, rather than one by one.
- **Logging out** has no effect while a test uses `ActingAs`, because it logs the user in on every request. To test logging out, sign in through your own login form first.
- **Links that open a new tab** open in the same one, so your test can carry on there. For a window that JavaScript opens, such as to sign in, use `WithinPopup`.
- **Iframes** are seen into with `WithinFrame`, as long as they're your own application's. Shadow DOM can't be seen into yet.

## License

Laravel Browser is open-sourced software licensed under the [MIT license](https://github.com/jackbayliss/laravel-browser/blob/main/LICENSE).
