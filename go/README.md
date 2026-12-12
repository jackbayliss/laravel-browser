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

You'll need Google Chrome, and Go 1.27 or newer. There's nothing to configure: install it, write a test, and run it.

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

Want to watch it happen? Set `HEADED=1` and Chrome opens on your screen, slowed down enough to follow:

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
| `AssertNoJavaScriptErrors()` | The page's JavaScript is healthy |

Need something that isn't here? `Text`, `URL`, and `Script` give you the value, so you can check it however you like.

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

Yes. GitHub's Ubuntu, Windows, and macOS runners come with Chrome, so `go test ./...` is all your workflow needs. Laravel Browser itself is tested on all three.

## Good to know

- **Server-sent events** reach the browser all at once when the response finishes, rather than one by one.
- **Logging out** has no effect while a test uses `ActingAs`, because it logs the user in on every request. To test logging out, sign in through your own login form first.
- **Links that open a new tab** open in the same one, so your test can carry on there. A tab that JavaScript opens by itself can't be tested yet.
- **Iframes and shadow DOM** can't be seen into yet, so text and buttons inside them aren't found.

## License

Laravel Browser is open-sourced software licensed under the [MIT license](https://github.com/jackbayliss/laravel-browser/blob/main/LICENSE).
