# laravel-browser

Browser tests for Laravel for Go (`go/`) and Laravel for Rust (`rust/`), run by [browser-driver](https://github.com/jackbayliss/browser-driver). Read README.md first.

Follow these rules exactly. If one gets in the way, stop and ask; don't work around it.

## The promise

- **Anyone can write a test.** A step names what a person sees ("Email address", "Sign up"), not how the page is built. If a new feature needs explaining, its API is wrong.
- **It just works.** One install command and one import: no provider, config, server, or `.gitignore` entry. The "New Laravel app" jobs do only what the README says. Never add a step to them to make them pass.
- **A failure says what to write instead.** Every step that can fail says what it couldn't do and what was on the page. Never report only a timeout.

## Two languages, one behaviour

- Go and Rust have the same steps and assertions, under each language's own names. Add, change, or remove them in both, with the README's tables, in one pull request.
- How elements are found, waited for, and checked lives in `page.js`, not in the clients. `go/page.js` and `rust/src/page.js` are the same file, because each language packages only its own directory: change one, then copy it over the other. A Go test fails when they differ.
- Both suites open the same pages, in `fixtures/`.

## browser-driver does the driving

- Both clients download the browser-driver release in `go/driver.go` and `rust/src/driver.rs`, and check it against the SHA-256 written there. To move to a new release, change the version and all five checksums in both files.
- Don't add another browser library. If the driver can't do something, change it there first.
- Clicks, typing, and files go through the driver, so the page gets real input. `page.js` sets a value itself only where a person couldn't type one: lists, dates, and sliders.

## Waiting

- Waits run in the page and end the moment what they wait for is true. Never add a `sleep` to a test or a client to fix a flake, and never raise a timeout. Find the race.
- Looking something up changes nothing, so it's asked again when the page navigates. Clicks and typing never are, as the first one may have worked.

## The test and the browser share one application

- The server runs the test's own application, inside its database transaction. A request the browser drops still runs to the end, because cancelling it breaks that transaction.
- Everything closes by itself when the test ends. A test never has to close anything.
- In Rust, `laravel_http` is internal to the framework and can change in any release. Use it only for what `laravel` doesn't export, and say why.

## Code

- Write it as Laravel would: expressive names, short functions, and comments that say *why*.
- **Go**: `gofmt`, `go vet`, and `staticcheck` pass. Every step calls `t.Helper()`, so a failure points at the test.
- **Rust**: `cargo fmt` and `cargo clippy --all-targets -- -D warnings` pass. Every step is `#[track_caller]`, for the same reason.

## Tests

- Every step and assertion has a test that it works, and one in `TestFailuresSayWhatToDo` (Go) and `failures!` (Rust) that it fails when it should, with the right message.
- Never skip, exclude, or re-run a test to make CI green. A flaky test is a real bug: run it in a loop until it passes every time.
- Before pushing: `go vet ./... && go test ./...` in `go/`, and `cargo clippy --all-targets -- -D warnings && cargo test` in `rust/`.
- Before claiming that something is faster, measure it, and give both numbers.

## Versions

- Go and Rust share one version. Go reads it from the tag `go/vX.Y.Z`, because its module is in a directory, and Rust from `rust/Cargo.toml`. Tag both at the same commit.
