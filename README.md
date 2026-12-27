# Laravel Browser

Write end-to-end tests for your [Laravel for Go](https://laravel.com/go/docs) or [Laravel for Rust](https://laravel.com/rust/docs) app that run in real Chrome and read like plain English. If you've used Laravel Dusk or Pest's browser testing in PHP, you'll feel at home.

**Laravel for Go**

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

**Laravel for Rust**

```rust
#[laravel::test]
async fn guests_can_sign_up(app: Application) {
    app.visit("/register")
        .fill("Name", "Taylor Otwell")
        .fill("Email", "taylor@laravel.com")
        .press("Sign up")
        .assert_see("Welcome, Taylor")
        .await;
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

You'll need Google Chrome, and Go 1.27 or Rust 1.99 (or newer). There's nothing to configure: install it, write a test, and run it. Using Docker? [Pull the image](#docker) instead of installing Chrome.

### Laravel for Go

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

### Laravel for Rust

Install the crate:

```shell
cargo add --dev laravel-browser
```

Then create `tests/browser.rs`, and run `cargo test`:

```rust
use laravel::testing::prelude::*;
use laravel_browser::Visit;

#[laravel::test]
async fn the_welcome_page(app: Application) {
    app.visit("/").assert_see("Let's get started").await;
}
```

The first run downloads browser-driver for you, so it takes a little longer.

> [!TIP]
> Does your app use Vite? Run `npm run build` first, so there are assets for the browser to load.

## Which version to install

The commands above install the newest version, which is for the newest Laravel. If your app is on an older one, pick the version that matches:

| Your Laravel for Go or Rust | Laravel Browser | Go | Rust |
| --- | --- | --- | --- |
| 0.7 | 0.4 | `go get github.com/jackbayliss/laravel-browser/go` | `cargo add --dev laravel-browser` |
| 0.4 | 0.3 | `go get github.com/jackbayliss/laravel-browser/go@v0.3.0` | `cargo add --dev laravel-browser@0.3` |
| 0.3 | 0.2 | `go get github.com/jackbayliss/laravel-browser/go@v0.2.1` | `cargo add --dev laravel-browser@0.2` |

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

```rust
page.within("#post-7", |post| post.press("Delete")).await;
```

## Testing as a logged-in user

Skip the login form and start as any user you like:

```go
browser.Visit(t, client.ActingAs(&user), "/dashboard").AssertSee("Hello, Taylor")
```

```rust
app.visit("/dashboard").acting_as(&user).assert_see("Hello, Taylor").await;
```

## Visiting named routes

Got a route's URL already? Visit it as it is, even a signed one:

```go
post := client.Create(factories.Post)

browser.Visit(t, client, client.Route("posts.show", "post", &post)).AssertSee(post.Title)
```

```rust
app.visit(route!(posts::show, &post)?).assert_see(&post.title).await;
```

## Testing Inertia and JavaScript pages

There's nothing special to do. Buttons that appear late or start out disabled, pages that change without reloading, and lists that fill in after a request are all waited for, for up to five seconds. You never have to guess how long to sleep.

Waiting on something slower, like a report or an AI response? Give it more time:

```go
page.Press("Create report").WaitUpTo(time.Minute).AssertSee("Your report is ready")
```

```rust
page.press("Create report").wait_up_to(1.minute()).assert_see("Your report is ready").await;
```

That's a limit, not a delay. If the report is ready in two seconds, your test carries on after two seconds.

To catch broken JavaScript, end your test with `AssertNoJavaScriptErrors()`, or `assert_no_javascript_errors()` in Rust.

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
HEADED=1 cargo test guests_can_sign_up
```

## Everything you can do

### Actions

| Go | Rust | What it does |
| --- | --- | --- |
| `Visit("/posts")` | `visit("/posts")` | Opens a page |
| `Press("Save")` | `press("Save")` | Presses a button |
| `Click("Read more")` | `click("Read more")` | Clicks a link, or anything else |
| `Fill("Title", "Hello")` | `fill("Title", "Hello")` | Fills in a field |
| `Keys("Search", "go", "{enter}")` | `keys("Search", ["go", "{enter}"])` | Types one key at a time |
| `Check("Remember me")` | `check("Remember me")` | Ticks a checkbox, flips a switch on, or picks a radio button |
| `Uncheck("Remember me")` | `uncheck("Remember me")` | Unticks a checkbox, or flips a switch off. For a radio button, check another one |
| `Select("Country", "Denmark")` | `select("Country", "Denmark")` | Picks from a dropdown |
| `Attach("Avatar", "me.png")` | `attach("Avatar", "me.png")` | Uploads a file |
| `Attach("Photos", "a.png", "b.png")` | `attach_many("Photos", ["a.png", "b.png"])` | Uploads several files |
| `Within("#post-7", …)` | `within("#post-7", …)` | Works inside one part of the page |
| `DoubleClick("Edit")` | `double_click("Edit")` | Clicks twice |
| `RightClick("File")` | `right_click("File")` | Opens a context menu |
| `Hover("Account")` | `hover("Account")` | Puts the mouse over something |
| `Drag("#card", "#done")` | `drag("#card", "#done")` | Drags one thing onto another |
| `DragBy("#handle", 30, 0)` | `drag_by("#handle", 30, 0)` | Drags something across and down by pixels |
| `Clear("Title")` | `clear("Title")` | Empties a field |
| `ScrollTo("Comments")` | `scroll_to("Comments")` | Scrolls to something |
| `Offline()` `Online()` | `offline()` `online()` | Cuts the network, or brings it back |
| `SetCookie("theme", "dark")` | `set_cookie("theme", "dark")` | Gives the browser a cookie |
| `On(browser.IPhone15)` | `on(Device::IPhone15)` | Shows the page as that phone or tablet would |
| `Locale("da-DK")` | `locale("da-DK")` | Sets the language and region |
| `Timezone("Asia/Tokyo")` | `timezone("Asia/Tokyo")` | Sets the time zone |
| `Geolocation(55.5, 12.5)` | `geolocation(55.5, 12.5)` | Puts the browser somewhere |
| `UserAgent("Bot")` | `user_agent("Bot")` | Changes what the browser says it is |
| `HoldKey("shift")` `ReleaseKey("shift")` | `hold_key("shift")` `release_key("shift")` | Holds a key down for the clicks in between |
| `WithinFrame("#payment", …)` | `within_frame("#payment", …)` | Works inside an iframe |
| `WithinPopup(…)` | `within_popup(…)` | Works in a window or tab the page opened |
| `WaitUpTo(time.Minute)` | `wait_up_to(1.minute())` | Gives the next steps longer than five seconds |
| `Back()` `Forward()` `Refresh()` | `back()` `forward()` `refresh()` | Uses the browser's own buttons |
| `AcceptDialog()` `DismissDialog()` | `accept_dialog()` `dismiss_dialog()` | Clicks OK or Cancel on an alert |
| `AnswerDialog("Taylor")` | `answer_dialog("Taylor")` | Answers a prompt |
| `OnMobile()` `Resize(800, 600)` | `on_mobile()` `resize(800, 600)` | Tests on a phone, or any other size |
| `InDarkMode()` | `in_dark_mode()` | Tests in dark mode |
| `Screenshot("page.png")` | `screenshot("page.png")` | Takes a screenshot |

### Assertions

| Go | Rust | What it checks |
| --- | --- | --- |
| `AssertSee("Saved")` | `assert_see("Saved")` | The text is on the page |
| `AssertDontSee("Saved")` | `assert_dont_see("Saved")` | The text isn't on the page |
| `AssertSeeIn("h1", "Posts")` | `assert_see_in("h1", "Posts")` | The text is in one part of the page |
| `AssertPathIs("/posts/*")` | `assert_path_is("/posts/*")` | You're on the right page |
| `AssertTitle("Posts")` | `assert_title("Posts")` | The page has this title |
| `AssertValue("Title", "Hello")` | `assert_value("Title", "Hello")` | A field has this value |
| `AssertChecked("Draft")` | `assert_checked("Draft")` | A checkbox, radio button, or switch is on |
| `AssertNotChecked("Draft")` | `assert_not_checked("Draft")` | It's off |
| `AssertEnabled("Save")` | `assert_enabled("Save")` | A button or field can be used |
| `AssertDisabled("Save")` | `assert_disabled("Save")` | It can't |
| `AssertVisible(".card")` | `assert_visible(".card")` | Something matches a CSS selector |
| `AssertMissing(".card")` | `assert_missing(".card")` | Nothing does, or it's hidden |
| `AssertCount("li", 3)` | `assert_count("li", 3)` | How many there are |
| `AssertDontSeeIn("h1", "Draft")` | `assert_dont_see_in("h1", "Draft")` | The text isn't in one part of the page |
| `AssertSeeAnythingIn("#total")` | `assert_see_anything_in("#total")` | That part says something |
| `AssertSeeNothingIn("#total")` | `assert_see_nothing_in("#total")` | That part says nothing |
| `AssertSeeLink("Docs")` | `assert_see_link("Docs")` | There is a link with this name |
| `AssertDontSeeLink("Admin")` | `assert_dont_see_link("Admin")` | There isn't |
| `AssertPathIsNot("/login")` | `assert_path_is_not("/login")` | You're not on that page |
| `AssertPathBeginsWith("/posts")` | `assert_path_begins_with("/posts")` | How the path begins |
| `AssertPathEndsWith("/edit")` | `assert_path_ends_with("/edit")` | How it ends |
| `AssertPathContains("posts")` | `assert_path_contains("posts")` | What it contains |
| `AssertURLIs("/posts?page=2")` | `assert_url_is("/posts?page=2")` | The whole address |
| `AssertQueryStringHas("page", "2")` | `assert_query_string_has("page", "2")` | The query string has this value |
| `AssertQueryStringPresent("page")` | `assert_query_string_present("page")` | It has this name |
| `AssertQueryStringMissing("page")` | `assert_query_string_missing("page")` | It doesn't |
| `AssertFragmentIs("comments")` | `assert_fragment_is("comments")` | The part after `#` |
| `AssertFragmentIsNot("top")` | `assert_fragment_is_not("top")` | It's something else |
| `AssertFragmentBeginsWith("comment-")` | `assert_fragment_begins_with("comment-")` | How it begins |
| `AssertTitleContains("Posts")` | `assert_title_contains("Posts")` | The title contains this |
| `AssertAttribute("a", "href", "/posts")` | `assert_attribute("a", "href", "/posts")` | An attribute has this value |
| `AssertAttributeContains("a", "rel", "help")` | `assert_attribute_contains("a", "rel", "help")` | An attribute contains this |
| `AssertAttributeDoesntContain("a", "rel", "help")` | `assert_attribute_doesnt_contain("a", "rel", "help")` | It doesn't |
| `AssertAttributeMissing("a", "target")` | `assert_attribute_missing("a", "target")` | There's no such attribute |
| `AssertAriaAttribute("a", "label", "Docs")` | `assert_aria_attribute("a", "label", "Docs")` | An `aria-` attribute |
| `AssertDataAttribute("a", "kind", "guide")` | `assert_data_attribute("a", "kind", "guide")` | A `data-` attribute |
| `AssertPresent("#modal")` | `assert_present("#modal")` | Something is on the page, even if it's hidden |
| `AssertNotPresent("#modal")` | `assert_not_present("#modal")` | It isn't there at all |
| `AssertFocused("Title")` | `assert_focused("Title")` | A field has the focus |
| `AssertNotFocused("Title")` | `assert_not_focused("Title")` | It doesn't |
| `AssertSelected("Country", "Denmark")` | `assert_selected("Country", "Denmark")` | An option is chosen |
| `AssertNotSelected("Country", "Denmark")` | `assert_not_selected("Country", "Denmark")` | It isn't |
| `AssertValueIsNot("Title", "Hello")` | `assert_value_is_not("Title", "Hello")` | A field has something else |
| `AssertIndeterminate("Select all")` | `assert_indeterminate("Select all")` | A checkbox is neither on nor off |
| `AssertSourceHas("<h1>")` | `assert_source_has("<h1>")` | The HTML has this |
| `AssertSourceMissing("<h1>")` | `assert_source_missing("<h1>")` | It doesn't |
| `AssertScript("document.title", "Posts")` | `assert_script("document.title", "Posts")` | A JavaScript expression comes to be this |
| `AssertDialogOpened("Sure?")` | `assert_dialog_opened("Sure?")` | A dialog opens with this message |
| `AssertNoBrokenImages()` | `assert_no_broken_images()` | Every picture loaded |
| `AssertNoConsoleLogs()` | `assert_no_console_logs()` | Nothing was written to the console |
| `AssertNoSmoke()` | `assert_no_smoke()` | No console logs or JavaScript errors |
| `AssertHasCookie("theme")` | `assert_has_cookie("theme")` | The browser has a cookie |
| `AssertCookieMissing("theme")` | `assert_cookie_missing("theme")` | It doesn't |
| `AssertNoAccessibilityIssues()` | `assert_no_accessibility_issues()` | No serious accessibility problems |
| `AssertScreenshotMatches("testdata/home.png")` | `assert_screenshot_matches("tests/screenshots/home.png")` | The page looks like the saved picture |
| `AssertNoJavaScriptErrors()` | `assert_no_javascript_errors()` | The page's JavaScript is healthy |

Need something that isn't here? `Text`, `Value`, `Attribute`, `Title`, `Content`, `URL`, and `Script` (lowercase in Rust) give you the value, so you can check it however you like.

Go can set the browser up before the first page is loaded, with `Open`:

```go
browser.Open(t, client).Locale("da-DK").On(browser.IPhone15).Visit("/")
```

## GitHub Actions

GitHub's runners already have Chrome, so your browser tests run with the rest of your suite. Build your assets with `npm run build` first, so the pages have their JavaScript. There's a whole workflow to copy for [Go](go/README.md#github-actions) and for [Rust](rust/README.md#github-actions).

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
docker compose exec app cargo test
```

### Watching tests in Docker

Tests run without a window unless you ask for one. To watch, open [localhost:6080](http://localhost:6080), and run a test with `HEADED=1`:

```shell
docker compose exec -e HEADED=1 app go test ./tests/feature -run GuestsCanSignUp
docker compose exec -e HEADED=1 app cargo test guests_can_sign_up
```

The browser appears in the page you opened, slowed down enough to follow. To use a VNC app instead, publish port `5900`.

## Working with AI agents

Give your agent the skill for browser tests, for [Go](go/README.md#working-with-ai-agents) or [Rust](rust/README.md#working-with-ai-agents). It covers writing them, running them, and what to do when one fails.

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

### Can I use Laravel Dusk with Laravel for Go or Laravel for Rust?

No, Laravel Dusk is a PHP package. Laravel Browser gives you the same kind of browser tests, written in Go or Rust, right next to the rest of your test suite.

### Can I use this with Laravel for PHP?

You don't need to. [browser-driver](https://github.com/jackbayliss/browser-driver) has its own PHP package, which runs the Laravel Dusk and Pest browser tests you already have.

### Do I need Playwright, Selenium, or ChromeDriver?

No. All you need is Google Chrome. There's no Node.js test runner, no Selenium server, and no ChromeDriver version to keep in step with your browser.

### Can I test Inertia apps built with React, Vue, or Svelte?

Yes. Your tests run in real Chrome, so the JavaScript runs exactly as it does for your users.

### Does it work in GitHub Actions?

Yes, on Ubuntu, Windows, and macOS runners. See [GitHub Actions](#github-actions) for a workflow to copy.

## Good to know

- **Server-sent events in Laravel for Go** reach the browser all at once when the response finishes, rather than one by one.
- **Logging out** has no effect while a test uses `ActingAs` or `acting_as`, because they log the user in on every request. To test logging out, sign in through your own login form first.
- **Links that open a new tab** open in the same one, so your test can carry on there. For a window that JavaScript opens, such as to sign in, use `WithinPopup` (`within_popup` in Rust).
- **Iframes** are seen into with `WithinFrame` (`within_frame` in Rust), as long as they're your own application's. Shadow DOM can't be seen into yet.

## License

Laravel Browser is open-sourced software licensed under the [MIT license](LICENSE).
