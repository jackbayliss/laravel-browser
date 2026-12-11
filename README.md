# Laravel Browser

Test your [Laravel for Go](https://github.com/laravel/go-framework) or [Laravel for Rust](https://github.com/laravel/rust-framework) application in a real browser. Say what a person would do, and what they should see:

**Go**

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

**Rust**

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

It's powered by [browser-driver](https://github.com/jackbayliss/browser-driver), the Rust daemon that also runs Laravel Dusk and Pest browser tests.

There's no server to start, no driver to install, and nothing to configure. It works with any page: server-rendered views, or React, Vue, and Svelte with Inertia.

> This is a community package. It isn't made or endorsed by Laravel.

## Installation

You need Google Chrome. The first test downloads [browser-driver](https://github.com/jackbayliss/browser-driver), checks that it's the release this package was tested with, and keeps it for next time.

**Go** 1.27 or newer:

```shell
go get github.com/jackbayliss/laravel-browser/go
```

```go
import browser "github.com/jackbayliss/laravel-browser/go"
```

**Rust** 1.99 or newer:

```shell
cargo add --dev --git https://github.com/jackbayliss/laravel-browser
```

```rust
use laravel::testing::prelude::*;
use laravel_browser::Visit;
```

Run your tests as you always do, with `go test ./...` or `cargo test`.

If your pages use Vite, build them first with `npm run build`.

## Naming things

Use the words on the page. A field goes by its label, and a button or link by its text.

When there are no words to use, these work too:

| You write | It finds |
| --- | --- |
| `"Email address"` | the field with that label or placeholder, or the button or link with that text |
| `"email"` | the field or button with that `name` or `id` |
| `"@save"` | the element marked `dusk="save"`, `data-test="save"`, or `data-testid="save"` |
| `"#save"` | the element that matches that CSS selector |

Exact matches win, so `"Save"` presses **Save** rather than **Save as draft**.

## Waiting

You don't. Every step waits up to five seconds for what it needs: for a button to appear, stop moving, and be enabled, or for text to show up. It carries on the moment that happens.

## Steps

| Go | Rust | |
| --- | --- | --- |
| `Visit("/posts")` | `visit("/posts")` | Go to a page |
| `Press("Save")` | `press("Save")` | Press a button |
| `Click("Read more")` | `click("Read more")` | Click a link, or anything else |
| `Fill("Title", "Hello")` | `fill("Title", "Hello")` | Fill in a field |
| `Keys("Search", "go", "{enter}")` | `keys("Search", ["go", "{enter}"])` | Type key by key |
| `Check("Remember me")` | `check("Remember me")` | Turn on a checkbox or switch, or choose a radio button |
| `Uncheck("Remember me")` | `uncheck("Remember me")` | Turn off a checkbox or switch |
| `Select("Country", "Denmark")` | `select("Country", "Denmark")` | Choose from a list |
| `Attach("Avatar", "me.png")` | `attach("Avatar", "me.png")` | Choose a file |
| `Within("#post-7", func(post *browser.Page) { … })` | `within("#post-7", \|post\| post.press("Delete"))` | Work in one part of the page |
| `Back()` `Forward()` `Refresh()` | `back()` `forward()` `refresh()` | Use the browser's buttons |
| `AcceptDialog()` `DismissDialog()` | `accept_dialog()` `dismiss_dialog()` | Answer an alert or confirm |
| `AcceptDialog("Taylor")` | `answer_dialog("Taylor")` | Answer a prompt |
| `OnMobile()` `Resize(800, 600)` | `on_mobile()` `resize(800, 600)` | Change the size of the page |
| `InDarkMode()` | `in_dark_mode()` | Use dark mode |
| `Screenshot("page.png")` | `screenshot("page.png")` | Take a picture |

## Assertions

| Go | Rust |
| --- | --- |
| `AssertSee("Saved")` `AssertDontSee("Saved")` | `assert_see("Saved")` `assert_dont_see("Saved")` |
| `AssertSeeIn("h1", "Posts")` | `assert_see_in("h1", "Posts")` |
| `AssertPathIs("/posts/*")` | `assert_path_is("/posts/*")` |
| `AssertTitle("Posts")` | `assert_title("Posts")` |
| `AssertValue("Title", "Hello")` | `assert_value("Title", "Hello")` |
| `AssertChecked("Draft")` `AssertNotChecked("Draft")` | `assert_checked("Draft")` `assert_not_checked("Draft")` |
| `AssertEnabled("Save")` `AssertDisabled("Save")` | `assert_enabled("Save")` `assert_disabled("Save")` |
| `AssertVisible(".card")` `AssertMissing(".card")` | `assert_visible(".card")` `assert_missing(".card")` |
| `AssertCount("li", 3)` | `assert_count("li", 3)` |
| `AssertNoJavaScriptErrors()` | `assert_no_javascript_errors()` |

To check something else, read it with `Text`, `URL`, or `Script` (`text`, `url`, or `script` in Rust).

## Logging in

Start as a user, without going through the login page:

```go
browser.Visit(t, client.ActingAs(&user), "/dashboard").AssertSee("Hello, Taylor")
```

```rust
app.visit("/dashboard").acting_as(&user).assert_see("Hello, Taylor").await;
```

## Your test and the browser share everything

The browser opens the test's own application, inside the test. It sees the rows your factories made, and you can check what it saved. Fakes work, and the database is put back afterwards, as in any other test.

## When a test fails

It says what it couldn't do, what was there instead, and what went wrong behind the scenes:

```
browser: couldn't press "Register": there's no button "Register"

The page has: "Sign up"

Page:         /register
Screenshot:   /tmp/laravel-browser/TestGuestsCanSignUp.png
```

Errors from your application and the page's JavaScript are listed too. Set `BROWSER_SCREENSHOTS` to keep the screenshots somewhere else.

To watch a test run, set `HEADED=1`:

```shell
HEADED=1 go test -run TestGuestsCanSignUp ./tests
HEADED=1 cargo test guests_can_sign_up
```

## Good to know

- In Go, a response reaches the browser once it's complete, so server-sent events don't arrive one by one.
- In Rust, `acting_as` stays for as long as the page is open, so logging out doesn't end it. To test that, log in through your own form.

## License

Laravel Browser is open-source software licensed under the [MIT license](LICENSE).
