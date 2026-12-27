---
name: testing-in-a-browser
description: Writes, runs, and debugs browser tests for Laravel for Rust applications with Laravel Browser, which drives real Chrome. Use when a test needs JavaScript or several pages (an Inertia page, a form, a dialog, a sign-up flow), when a browser test fails, or when setting browser tests up in Docker or GitHub Actions.
---

# Testing Laravel for Rust Applications in a Browser

Laravel Browser opens the test's own application in Chrome. The browser and the test share one database transaction, clock, and set of fakes, so there's no server to start and nothing to clean up.

Most tests should still be HTTP feature tests, which are faster. Write a browser test when the behavior depends on JavaScript, or on moving between pages.

## Before the First Test

1. Install it: `cargo add --dev laravel-browser`.
2. Google Chrome or Chromium has to be on the machine, or in the Docker image below. ChromeDriver, Selenium, and Playwright aren't used, so don't install them.
3. Run `npm run build`, and again after changing anything in `resources/`. The browser loads the built assets, so a stale build tests old code.

## Writing a Test

Put it in `tests/`, beside the other tests. A chain does nothing until it's awaited:

```rust
use app::models::User;
use laravel::testing::prelude::*;
use laravel_browser::Visit;

#[laravel::test]
async fn users_can_publish_a_post(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.visit("/posts/create")
        .acting_as(&user)
        .fill("Title", "Hello World")
        .press("Publish")
        .assert_see("Post published")
        .assert_no_javascript_errors()
        .await;

    Ok(())
}
```

- **Name things as a person reads them:** a field by its label, a button or link by its text. Read the page's component to get the words right. Use a CSS selector, or `"@name"` for a `data-test="name"` attribute, only when there's nothing to read.
- **Never sleep.** Every step and assertion waits up to five seconds by itself. For something slower, put `wait_up_to(1.minute())` before the step that needs it.
- **After a step that saves something, assert what the page shows.** `assert_see` waits for it. Only then check the database.
- **Use `within`** to act in one part of the page when several buttons share a name.
- **Use `acting_as`** rather than filling in the login form, except in a test of logging in or out. It logs the user in on every request, so logging out has no effect.
- **Visit a route by its URL:** `route!(posts::show, &post)?` works in `visit` as it is.

The README lists every step and assertion. Read it at https://docs.rs/crate/laravel-browser/latest. Never guess one from Laravel Dusk or Pest.

Every step and assertion there is. Don't invent others.

- Steps: `visit`, `press`, `click`, `fill`, `keys`, `check`, `uncheck`, `select`, `attach`, `within`, `wait_up_to`, `back`, `forward`, `refresh`, `accept_dialog`, `dismiss_dialog`, `answer_dialog`, `on_mobile`, `resize`, `in_dark_mode`, `screenshot`, `double_click`, `right_click`, `hover`, `drag`, `drag_by`, `clear`, `scroll_to`, `offline`, `online`, `set_cookie`, `on`, `locale`, `timezone`, `geolocation`, `user_agent`, `hold_key`, `release_key`, `within_frame`, `within_popup`
- Assertions: `assert_see`, `assert_dont_see`, `assert_see_in`, `assert_path_is`, `assert_title`, `assert_value`, `assert_checked`, `assert_not_checked`, `assert_enabled`, `assert_disabled`, `assert_visible`, `assert_missing`, `assert_count`, `assert_no_javascript_errors`, `assert_dont_see_in`, `assert_see_anything_in`, `assert_see_nothing_in`, `assert_see_link`, `assert_dont_see_link`, `assert_path_is_not`, `assert_path_begins_with`, `assert_path_ends_with`, `assert_path_contains`, `assert_url_is`, `assert_query_string_has`, `assert_query_string_present`, `assert_query_string_missing`, `assert_fragment_is`, `assert_fragment_is_not`, `assert_fragment_begins_with`, `assert_title_contains`, `assert_attribute`, `assert_attribute_contains`, `assert_attribute_doesnt_contain`, `assert_attribute_missing`, `assert_aria_attribute`, `assert_data_attribute`, `assert_present`, `assert_not_present`, `assert_focused`, `assert_not_focused`, `assert_selected`, `assert_not_selected`, `assert_value_is_not`, `assert_indeterminate`, `assert_source_has`, `assert_source_missing`, `assert_script`, `assert_dialog_opened`, `assert_no_broken_images`, `assert_no_console_logs`, `assert_no_smoke`, `assert_has_cookie`, `assert_cookie_missing`, `assert_no_accessibility_issues`, `assert_screenshot_matches`
- Values: `text`, `value`, `attribute`, `title`, `content`, `url`, `script`, `cookie`

## Running It

```shell
cargo test users_can_publish_a_post
```

`HEADED=1` shows the browser to a person who's watching, and slows the test down so that they can follow. Leave it off otherwise.

## When It Fails

Read the whole message. It says what couldn't be done, what the page has instead, and which page it was on:

```
browser: couldn't press "Register": there's no button "Register"

The page has: "Sign up"

Page:         /register
Screenshot:   /tmp/laravel-browser/guests_can_sign_up.png
```

1. **Open the screenshot.** It's the page as it was when the test failed.
2. **Look for `Server error:` and `JavaScript:` lines.** They're usually the cause, so fix those first.
3. **If the page is blank or out of date,** run `npm run build`.
4. **If something "is covering it",** a dialog, banner, or toast is on top. Close it in the test, as a person would.
5. **If it only fails sometimes,** something on the page happens late. Assert what shows that the page is ready. Never add a sleep or a retry.

To look around, add `screenshot("page.png")` to the chain, then take it out when you're done.

| Error | Fix |
| --- | --- |
| `could not start Chrome` | Install Chrome or Chromium, or set `BROWSER_DRIVER_CHROME` to its path |
| `Chrome has no screen` | Turn `HEADED` off, or use the Docker image |
| `could not reach the browser` | Start the `browser` service, or correct `BROWSER_DRIVER_URL` |
| `the page crashed` | The container ran out of memory. Give it more, or run fewer tests at once |
| `couldn't download the browser driver` | The first run needs GitHub. Download the file it names, and set `BROWSER_DRIVER_BINARY` to its path |

## Docker

Use the browser-driver image, which has Chrome in it. Never install a browser in the app's own image, or add a Selenium or Playwright container. In `compose.yaml`:

```yaml
services:
  app:
    environment:
      BROWSER_DRIVER_URL: browser:9222

  browser:
    image: ghcr.io/jackbayliss/browser-driver
    ports:
      - '127.0.0.1:6080:6080'
```

Run `docker compose up -d`, then the tests as usual with `docker compose exec app cargo test`.

When a person wants to watch, ask them to open http://localhost:6080, and run the test with its browser showing:

```shell
docker compose exec -e HEADED=1 app cargo test users_can_publish_a_post
```

## GitHub Actions

GitHub's runners have Chrome, so browser tests run with the rest of the suite. The step that's easy to miss is building the assets before the tests. This is a whole workflow:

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

Leave out `services` and `DATABASE_URL` if the tests use SQLite. Screenshots of failed tests are in the run's artifacts.

## Settings

All of these are optional. Set them in the environment, as they aren't read from `.env`:

| Variable | What it does |
| --- | --- |
| `HEADED=1` | Shows the browser, slowed down enough to follow |
| `BROWSER_SCREENSHOTS` | The folder for screenshots of failed tests, rather than `laravel-browser` in your temporary folder |
| `BROWSER_DRIVER_URL` | Where the Docker image is running, such as `browser:9222` |
| `BROWSER_DRIVER_CHROME` | The Chrome or Chromium to run, when it isn't found for you |
| `BROWSER_DRIVER_CHROME_ARGS` | Extra Chrome flags, separated by spaces |
| `BROWSER_DRIVER_WINDOW` | The size of the window, such as `1280,720` |
| `BROWSER_DRIVER_ANIMATION_SPEED` | How many times faster to play CSS animations, such as `10` |
| `BROWSER_DRIVER_BINARY` | A browser-driver you downloaded yourself, for a machine that can't reach GitHub |
| `BROWSER_DRIVER_CACHE` | Where the downloaded browser-driver is kept |
| `BROWSER_DRIVER_DOWNLOAD_URL` | A mirror to download browser-driver from |
