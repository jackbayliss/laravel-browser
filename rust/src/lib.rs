//! Browser testing for [Laravel for Rust](https://laravel.com/rust). Write end-to-end tests that run
//! in real Chrome and read like plain English:
//!
//! ```ignore
//! use laravel::testing::prelude::*;
//! use laravel_browser::Visit;
//!
//! #[laravel::test]
//! async fn guests_can_sign_up(app: Application) {
//!     app.visit("/register")
//!         .fill("Name", "Taylor Otwell")
//!         .fill("Email", "taylor@laravel.com")
//!         .press("Sign up")
//!         .assert_see("Welcome, Taylor")
//!         .await;
//! }
//! ```
//!
//! There's nothing to set up. [browser-driver](https://github.com/jackbayliss/browser-driver) drives
//! the Chrome you already have, and it opens the test's own application: the same database
//! transaction, fakes, and clock.
//!
//! Name things as they appear on the page, such as a field's label or a button's text. A field's
//! name or placeholder works too, and so does a CSS selector, or `"@save"` for an element marked
//! `dusk="save"`, `data-test="save"`, or `data-testid="save"`.
//!
//! Every step waits up to five seconds for what it needs, so tests never sleep.
//! [`wait_up_to`](Steps::wait_up_to) gives a slow page longer. A step that can't be done panics with
//! what was on the page instead, and the line the step is on.

mod accessibility;
mod driver;
mod page;
mod server;
mod settings;

pub use page::{Page, Steps, Visit};
pub use settings::Device;
