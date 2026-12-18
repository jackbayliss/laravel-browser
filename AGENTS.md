# laravel-browser

Browser tests for Laravel for Go (`go/`) and Laravel for Rust (`rust/`). `README.md` shows how people use it. `go/README.md` is the same for Go alone, which pkg.go.dev shows, and `rust/README.md` for Rust alone, which crates.io shows.

## How it works

**[browser-driver](https://github.com/jackbayliss/browser-driver) controls Chrome. This repository doesn't.** browser-driver is my own project too, in its own repository. It's a program called `driverd` that opens pages, clicks, types, and takes screenshots. This repository is the simple API on top:

```
test → go/ or rust/ → driverd → Chrome → the test's own application
```

| File | What it does |
| --- | --- |
| `go/driver.go`, `rust/src/driver.rs` | Downloads `driverd`, starts it, and sends it commands: one line of JSON each, over TCP |
| `go/server.go`, `rust/src/server.rs` | Serves the test's application to the browser |
| `go/browser.go`, `rust/src/page.rs` | The steps and assertions people write |
| `go/page.js`, `rust/src/page.js` | Runs in the page: finds elements, waits for them, and checks them |
| `fixtures/` | The pages both test suites open |
| `go/skills/`, `rust/skills/` | What people give their own agents, to write browser tests in their apps |

`driverd` isn't in `go.mod` or `Cargo.toml`. Its version and checksums are written in the two driver files, so to upgrade it, change both. Its commands are listed in `crates/driverd/src/main.rs` in its own repository.

## Rules

If a rule gets in the way, stop and ask.

1. **browser-driver does the driving.** Never add Playwright, Selenium, chromiumoxide, or chromedp. If `driverd` can't do something, add it there first.
2. **Go and Rust match.** A step or assertion is added, changed, or removed in both, and in the tables of all three READMEs. A change to how tests are written or run goes in both `SKILL.md` files too.
3. **The two `page.js` files are identical.** Edit one and copy it over the other. A test checks.
4. **No setup.** Installing is one command and one import. Never add a config file, a provider, or a step to the "New Laravel app" CI jobs.
5. **No sleeping.** Waits run in `page.js` and end the moment they're met. Never add a sleep or raise a timeout to fix a flaky test: find the race.
6. **Failures help.** They say what couldn't be done, and what was on the page instead.
7. **Never repeat a click or typing** after the page changes, as the first may have worked. Looking something up is safe to repeat.
8. **Never cancel the application's requests** when the browser drops them. They share the test's database transaction, and cancelling one breaks it.

## Code

Write it as Laravel would: expressive names, short functions, and comments that say why.

Each step fails on the test's own line, so start it with `t.Helper()` in Go, and mark it `#[track_caller]` in Rust. `laravel_http` is internal to Laravel for Rust and can change in any release, so use it only for what `laravel` doesn't export.

## Laravel for Rust versions

An app and this crate have to share one `laravel-rust`, or `visit` isn't found on the app's `Application`. So `rust/Cargo.toml` allows a range of versions, the same for `laravel-rust` and `laravel-rust-http`. When a new one is released, raise the end of the range, update `Cargo.lock` to it, add the one before it to the `laravel` job in `tests.yml`, and change the versions in the READMEs. Only drop an old version when it can't be supported, and release that as a breaking change.

## Testing

Each step needs two tests: that it works, and that it fails with the right message (`TestFailuresSayWhatToDo` in Go, `failures!` in Rust). Never skip a test to make CI pass.

```shell
cd go && go vet ./... && go test ./...
cd rust && cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
```

## Releasing

Both languages share one version. Set it in `rust/Cargo.toml`, run `cargo check` so `Cargo.lock` has it too, and push that to `main`. Then run the Release workflow from the Actions tab. It runs every test, publishes the crate, and tags `go/vX.Y.Z` for Go, whose module is in a directory. Never tag by hand, as neither registry lets a version be replaced.
