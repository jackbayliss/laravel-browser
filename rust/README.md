# Laravel Browser for Rust

Write end-to-end tests for your [Laravel for Rust](https://laravel.com/rust/docs) app that run in real Chrome and read like plain English. If you've used Laravel Dusk or Pest's browser testing in PHP, you'll feel at home.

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
- **Feels like any other Laravel test.** Factories, fakes, `acting_as`, and database refreshing all work as they normally do.
- **Failures you can fix.** You see what went wrong, what was on the page instead, and a screenshot.

Behind the scenes, [browser-driver](https://github.com/jackbayliss/browser-driver) controls Chrome. It's a small Rust program that runs Laravel Dusk and Pest browser tests too.

> Laravel Browser is a community package. It isn't made or endorsed by Laravel.

## Getting started

You'll need Google Chrome, and Rust 1.99 or newer. There's nothing to configure: install it, write a test, and run it. Using Docker? [Pull the image](#docker) instead of installing Chrome.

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

Does your app use Vite? Run `npm run build` first, so there are assets for the browser to load.

## Which version to install

The command above installs the newest version, which is for the newest Laravel for Rust. If your app is on an older one, pick the version that matches:

| Your Laravel for Rust | Laravel Browser | Install it with |
| --- | --- | --- |
| 0.7 | 0.4 | `cargo add --dev laravel-browser` |
| 0.4 | 0.3 | `cargo add --dev laravel-browser@0.3` |
| 0.3 | 0.2 | `cargo add --dev laravel-browser@0.2` |

Versions follow [semantic versioning](https://semver.org). Until 1.0, a new minor version, such as 0.4.0, can have breaking changes, and a patch, such as 0.3.1, never does. Each one's changes are on the [releases page](https://github.com/jackbayliss/laravel-browser/releases).

## Finding fields, buttons, and links

Write what you see. If the label says "Email address", that's the name of the field. If the button says "Sign up", press "Sign up":

```rust
page.fill("Email address", "taylor@laravel.com").press("Sign up").await;
```

Your tests keep working when the HTML changes, and they fail when a label goes missing, which your users would notice too.

Sometimes there's nothing to read, like a button that's only an icon. Give it a `data-test` attribute and put an `@` in front of its name:

```html
<button data-test="archive"><svg>…</svg></button>
```

```rust
page.press("@archive").await;
```

`dusk` and `data-testid` attributes work as well. So do placeholders, `name` and `id` attributes, and CSS selectors such as `"#archive"`.

Got a "Save" button next to "Save as draft"? `press("Save")` presses "Save", because an exact match always wins. And when every post has its own "Delete" button, say which post you mean:

```rust
page.within("#post-7", |post| post.press("Delete")).await;
```

## Testing as a logged-in user

Skip the login form and start as any user you like:

```rust
app.visit("/dashboard").acting_as(&user).assert_see("Hello, Taylor").await;
```

## Visiting named routes

Got a route's URL already? Visit it as it is, even a signed one:

```rust
app.visit(route!(posts::show, &post)?).assert_see(&post.title).await;
```

## Testing Inertia and JavaScript pages

There's nothing special to do. Buttons that appear late or start out disabled, pages that change without reloading, and lists that fill in after a request are all waited for, for up to five seconds. You never have to guess how long to sleep.

Waiting on something slower, like a report or an AI response? Give it more time:

```rust
page.press("Create report").wait_up_to(1.minute()).assert_see("Your report is ready").await;
```

That's a limit, not a delay. If the report is ready in two seconds, your test carries on after two seconds.

To catch broken JavaScript, end your test with `assert_no_javascript_errors()`.

## Checking the database

The browser opens the same app your test is using, inside the same database transaction. Create a post with a factory and it's on the page. Save a form in the browser and your test can look up the row. It's all rolled back when the test ends.

## When a test fails

You'll get a message you can act on:

```
browser: couldn't press "Register": there's no button "Register"

The page has: "Sign up"

Page:         /register
Screenshot:   /tmp/laravel-browser/guests_can_sign_up.png

at tests/browser.rs:9:10
```

If your app returned an error, or the page's JavaScript broke, that's in there too. To keep the screenshots somewhere else, such as for your CI to upload, set `BROWSER_SCREENSHOTS` to a folder.

Want to watch it happen? Set `HEADED=1` and Chrome opens on your screen, slowed down enough to follow ([in Docker too](#watching-tests-in-docker)):

```shell
HEADED=1 cargo test guests_can_sign_up
```

## Everything you can do

### Actions

| Step | What it does |
| --- | --- |
| `visit("/posts")` | Opens a page |
| `press("Save")` | Presses a button |
| `click("Read more")` | Clicks a link, or anything else |
| `fill("Title", "Hello")` | Fills in a field |
| `keys("Search", ["go", "{enter}"])` | Types one key at a time |
| `check("Remember me")` | Ticks a checkbox, flips a switch on, or picks a radio button |
| `uncheck("Remember me")` | Unticks a checkbox, or flips a switch off. For a radio button, check another one |
| `select("Country", "Denmark")` | Picks from a dropdown |
| `attach("Avatar", "me.png")` | Uploads a file |
| `attach_many("Photos", ["a.png", "b.png"])` | Uploads several files |
| `within("#post-7", …)` | Works inside one part of the page |
| `double_click("Edit")` | Clicks twice |
| `right_click("File")` | Opens a context menu |
| `hover("Account")` | Puts the mouse over something |
| `drag("#card", "#done")` | Drags one thing onto another |
| `drag_by("#handle", 30, 0)` | Drags something across and down by pixels |
| `clear("Title")` | Empties a field |
| `scroll_to("Comments")` | Scrolls to something |
| `offline()` `online()` | Cuts the network, or brings it back |
| `set_cookie("theme", "dark")` | Gives the browser a cookie |
| `on(Device::IPhone15)` | Shows the page as that phone or tablet would |
| `locale("da-DK")` | Sets the language and region |
| `timezone("Asia/Tokyo")` | Sets the time zone |
| `geolocation(55.5, 12.5)` | Puts the browser somewhere |
| `user_agent("Bot")` | Changes what the browser says it is |
| `hold_key("shift")` `release_key("shift")` | Holds a key down for the clicks in between |
| `within_frame("#payment", …)` | Works inside an iframe |
| `within_popup(…)` | Works in a window or tab the page opened |
| `wait_up_to(1.minute())` | Gives the next steps longer than five seconds |
| `back()` `forward()` `refresh()` | Uses the browser's own buttons |
| `accept_dialog()` `dismiss_dialog()` | Clicks OK or Cancel on an alert |
| `answer_dialog("Taylor")` | Answers a prompt |
| `on_mobile()` `resize(800, 600)` | Tests on a phone, or any other size |
| `in_dark_mode()` | Tests in dark mode |
| `screenshot("page.png")` | Takes a screenshot |

### Assertions

| Assertion | What it checks |
| --- | --- |
| `assert_see("Saved")` | The text is on the page |
| `assert_dont_see("Saved")` | The text isn't on the page |
| `assert_see_in("h1", "Posts")` | The text is in one part of the page |
| `assert_path_is("/posts/*")` | You're on the right page |
| `assert_title("Posts")` | The page has this title |
| `assert_value("Title", "Hello")` | A field has this value |
| `assert_checked("Draft")` | A checkbox, radio button, or switch is on |
| `assert_not_checked("Draft")` | It's off |
| `assert_enabled("Save")` | A button or field can be used |
| `assert_disabled("Save")` | It can't |
| `assert_visible(".card")` | Something matches a CSS selector |
| `assert_missing(".card")` | Nothing does, or it's hidden |
| `assert_count("li", 3)` | How many there are |
| `assert_dont_see_in("h1", "Draft")` | The text isn't in one part of the page |
| `assert_see_anything_in("#total")` | That part says something |
| `assert_see_nothing_in("#total")` | That part says nothing |
| `assert_see_link("Docs")` | There is a link with this name |
| `assert_dont_see_link("Admin")` | There isn't |
| `assert_path_is_not("/login")` | You're not on that page |
| `assert_path_begins_with("/posts")` | How the path begins |
| `assert_path_ends_with("/edit")` | How it ends |
| `assert_path_contains("posts")` | What it contains |
| `assert_url_is("/posts?page=2")` | The whole address |
| `assert_query_string_has("page", "2")` | The query string has this value |
| `assert_query_string_present("page")` | It has this name |
| `assert_query_string_missing("page")` | It doesn't |
| `assert_fragment_is("comments")` | The part after `#` |
| `assert_fragment_is_not("top")` | It's something else |
| `assert_fragment_begins_with("comment-")` | How it begins |
| `assert_title_contains("Posts")` | The title contains this |
| `assert_attribute("a", "href", "/posts")` | An attribute has this value |
| `assert_attribute_contains("a", "rel", "help")` | An attribute contains this |
| `assert_attribute_doesnt_contain("a", "rel", "help")` | It doesn't |
| `assert_attribute_missing("a", "target")` | There's no such attribute |
| `assert_aria_attribute("a", "label", "Docs")` | An `aria-` attribute |
| `assert_data_attribute("a", "kind", "guide")` | A `data-` attribute |
| `assert_present("#modal")` | Something is on the page, even if it's hidden |
| `assert_not_present("#modal")` | It isn't there at all |
| `assert_focused("Title")` | A field has the focus |
| `assert_not_focused("Title")` | It doesn't |
| `assert_selected("Country", "Denmark")` | An option is chosen |
| `assert_not_selected("Country", "Denmark")` | It isn't |
| `assert_value_is_not("Title", "Hello")` | A field has something else |
| `assert_indeterminate("Select all")` | A checkbox is neither on nor off |
| `assert_source_has("<h1>")` | The HTML has this |
| `assert_source_missing("<h1>")` | It doesn't |
| `assert_script("document.title", "Posts")` | A JavaScript expression comes to be this |
| `assert_dialog_opened("Sure?")` | A dialog opens with this message |
| `assert_no_broken_images()` | Every picture loaded |
| `assert_no_console_logs()` | Nothing was written to the console |
| `assert_no_smoke()` | No console logs or JavaScript errors |
| `assert_has_cookie("theme")` | The browser has a cookie |
| `assert_cookie_missing("theme")` | It doesn't |
| `assert_no_accessibility_issues()` | No serious accessibility problems |
| `assert_screenshot_matches("tests/screenshots/home.png")` | The page looks like the saved picture |
| `assert_no_javascript_errors()` | The page's JavaScript is healthy |

Need something that isn't here? `text`, `value`, `attribute`, `title`, `content`, `url`, and `script` give you the value, so you can check it however you like.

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

      - uses: dtolnay/rust-toolchain@stable

      - uses: Swatinem/rust-cache@v2

      - uses: actions/setup-node@v7
        with:
          node-version: 24
          cache: npm

      - run: npm ci

      - run: npm run build

      - run: cargo test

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
docker compose exec app cargo test
```

### Watching tests in Docker

Tests run without a window unless you ask for one. To watch, open [localhost:6080](http://localhost:6080), and run a test with `HEADED=1`:

```shell
docker compose exec -e HEADED=1 app cargo test guests_can_sign_up
```

The browser appears in the page you opened, slowed down enough to follow. To use a VNC app instead, publish port `5900`.

## Working with AI agents

Give your agent the skill for browser tests. It covers writing them, running them, and what to do when one fails:

```shell
curl -fsSL --create-dirs -o .agents/skills/testing-in-a-browser/SKILL.md https://raw.githubusercontent.com/jackbayliss/laravel-browser/main/rust/skills/testing-in-a-browser/SKILL.md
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

### Can I use Laravel Dusk with Laravel for Rust?

No, Laravel Dusk is a PHP package. Laravel Browser gives you the same kind of browser tests, written in Rust, right next to the rest of your test suite.

### Can I use this with Laravel for PHP?

You don't need to. [browser-driver](https://github.com/jackbayliss/browser-driver) has its own PHP package, which runs the Laravel Dusk and Pest browser tests you already have.

### Do I need Playwright, Selenium, or ChromeDriver?

No. All you need is Google Chrome. There's no Node.js test runner, no Selenium server, and no ChromeDriver version to keep in step with your browser.

### Can I test Inertia apps built with React, Vue, or Svelte?

Yes. Your tests run in real Chrome, so the JavaScript runs exactly as it does for your users.

### Does it work in GitHub Actions?

Yes, on Ubuntu, Windows, and macOS runners. See [GitHub Actions](#github-actions) for a workflow to copy.

## Good to know

- **Logging out** has no effect while a test uses `acting_as`, because it logs the user in on every request. To test logging out, sign in through your own login form first.
- **Links that open a new tab** open in the same one, so your test can carry on there. For a window that JavaScript opens, such as to sign in, use `within_popup`.
- **Iframes** are seen into with `within_frame`, as long as they're your own application's. Shadow DOM can't be seen into yet.

## License

Laravel Browser is open-sourced software licensed under the [MIT license](https://github.com/jackbayliss/laravel-browser/blob/main/LICENSE).
