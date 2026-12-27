use std::fmt::{self, Write as _};
use std::future::{Future, IntoFuture};
use std::panic::Location;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::{Arc, Mutex as SyncMutex, PoisonError};
use std::time::{Duration, Instant};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use laravel::Application;
use laravel::auth::Authenticatable;
use laravel::time::ExactDuration;
use laravel_http::auth::RequestUser;
use serde_json::{Value, json};
use tokio::sync::Mutex;

use crate::accessibility;
use crate::driver::Connection;
use crate::server::{Extend, Server};
use crate::settings::{Device, Emulated, modifier};

/// Stops everything that moves, so the same page always gives the same picture.
const STILL: &str = "document.head.insertAdjacentHTML('beforeend', '<style id=\"__still\">*, *::before, *::after { animation: none !important; transition: none !important; caret-color: transparent !important; }</style>')";

/// How long each step waits for what it needs, until `wait_up_to` changes it.
const TIMEOUT: Duration = Duration::from_secs(5);

/// The script that finds things and checks them, the same one the Go package uses.
const RUNTIME: &str = include_str!("page.js");

/// Errors that mean the page went away, rather than that something failed.
const NAVIGATED: [&str; 5] = [
    "Execution context was destroyed",
    "Cannot find default execution context",
    "Inspected target navigated or closed",
    "driver runtime missing",
    // Chrome takes a moment to have a new frame ready.
    "Cannot find context with specified id",
];

/// Opens an application in a browser.
pub trait Visit {
    /// Open `path` in a browser of its own, with no cookies in it. The path may be one of the
    /// application's own URLs, such as from `route!` or `signed_route`.
    ///
    /// Add steps, then await them all at once. That gives you the [`Page`], which takes more steps:
    ///
    /// ```ignore
    /// let page = app.visit("/posts").assert_see("First post").await;
    ///
    /// page.click("First post").assert_path_is("/posts/1").await;
    /// ```
    fn visit(&self, path: impl Into<String>) -> Steps;
}

impl Visit for Application {
    #[track_caller]
    fn visit(&self, path: impl Into<String>) -> Steps {
        Steps {
            on: On::Application(self.clone()),
            extend: Vec::new(),
            steps: Vec::new(),
            scopes: Vec::new(),
            frames: Vec::new(),
        }
        .visit(path)
    }
}

/// A page open in the browser. It closes when the test ends.
#[derive(Clone)]
pub struct Page {
    tab: Arc<Tab>,
}

struct Tab {
    connection: Mutex<Connection>,
    server: Server,
    /// What the page has written to the console, as each entry's level and message.
    console: SyncMutex<Vec<(String, String)>>,
    emulated: SyncMutex<Emulated>,
    /// The iframe that the step being taken is in.
    frame: SyncMutex<Option<String>>,
}

impl fmt::Debug for Page {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Page")
            .field("application", &self.tab.server.url())
            .finish_non_exhaustive()
    }
}

enum On {
    Application(Application),
    Page(Page),
}

/// Steps to take on a page, in order. They run when you await them.
#[must_use = "these steps do nothing until you `.await` them"]
pub struct Steps {
    on: On,
    extend: Vec<Extend>,
    steps: Vec<Step>,
    scopes: Vec<String>,
    /// The CSS selectors of the iframes that steps are inside, outermost first.
    frames: Vec<String>,
}

impl fmt::Debug for Steps {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_list()
            .entries(self.steps.iter().map(|step| &step.what))
            .finish()
    }
}

struct Step {
    /// What the step does, as in "couldn't press "Save"".
    what: String,
    scopes: Vec<String>,
    frames: Vec<String>,
    /// Whether it sets the browser up, so it can go before the first visit.
    setting: bool,
    location: &'static Location<'static>,
    action: Action,
}

enum Action {
    Visit(String),
    Refresh,
    /// A driver command that isn't about an element.
    Send(&'static str, Value),
    /// Find an element, then have the driver act on it with trusted input.
    Act {
        find: &'static str,
        args: Value,
        command: &'static str,
        payload: Value,
    },
    Select {
        field: String,
        option: String,
    },
    Attach {
        field: String,
        files: Vec<PathBuf>,
    },
    /// Ask the page whether something is so.
    Ask(&'static str, Value),
    PathIs(String),
    NoJavaScriptErrors,
    WaitUpTo(Duration),
    Hover(String),
    Drag {
        from: String,
        to: String,
    },
    DragBy {
        name: String,
        offset: [i32; 2],
    },
    Compare {
        part: &'static str,
        comparison: &'static str,
        expected: String,
    },
    Script {
        javascript: String,
        expected: Value,
    },
    NoConsoleLogs,
    NoSmoke,
    DialogOpened(String),
    Device(Device),
    UserAgent(String),
    Locale(String),
    Geolocation(f64, f64),
    SetCookie(String, String),
    Network {
        offline: bool,
    },
    Key {
        name: String,
        down: bool,
    },
    Cookie {
        name: String,
        present: bool,
    },
    Accessible,
    OpenPopup,
    ClosePopup,
    ScreenshotMatches(PathBuf),
}

/// Defines each step on both [`Steps`] and [`Page`], so a chain starts from either.
macro_rules! steps {
    ($($(#[$doc:meta])* fn $name:ident($($argument:ident: $type:ty),*) $(where $generic:ident: $bound:path)? { $what:expr => $action:expr })*) => {
        impl Steps {
            $(
                $(#[$doc])*
                #[track_caller]
                pub fn $name(self, $($argument: $type),*) -> Self {
                    let (what, action) = { $(let $argument = $argument.into();)* ($what, $action) };
                    self.then(what, action)
                }
            )*
        }

        impl Page {
            $(
                $(#[$doc])*
                #[track_caller]
                pub fn $name(&self, $($argument: $type),*) -> Steps {
                    self.steps().$name($($argument),*)
                }
            )*
        }
    };
}

steps! {
    /// Go to another path of the application, or to a full URL.
    fn visit(path: impl Into<String>) {
        { let path: &String = &path; format!("visit {path:?}") } => Action::Visit(path)
    }
    /// Go back a page, as the browser's back button does.
    fn back() { "go back".to_owned() => Action::Send("back", Value::Null) }
    /// Go forward a page, as the browser's forward button does.
    fn forward() { "go forward".to_owned() => Action::Send("forward", Value::Null) }
    /// Load the page again.
    fn refresh() { "refresh the page".to_owned() => Action::Refresh }

    /// Type a value into a field, replacing what's there. Name the field by its label, as in
    /// `fill("Email address", "taylor@laravel.com")`.
    ///
    /// Dates and times are written as HTML has them, such as `2026-12-25` and `14:30`.
    fn fill(field: impl Into<String>, value: impl Into<String>) {
        { let field: &String = &field; format!("fill {field:?}") } => {
            let value: String = value;
            Action::Act { find: "fill", args: json!([field, value]), command: "fill", payload: json!({ "text": value }) }
        }
    }
    /// Press a button, named by its text. If that loads a page, this waits for it.
    fn press(button: impl Into<String>) {
        { let button: &String = &button; format!("press {button:?}") } =>
            Action::Act { find: "press", args: json!([button]), command: "click", payload: Value::Null }
    }
    /// Click a link, or anything else on the page, named by its text. If that loads a page, this
    /// waits for it.
    fn click(name: impl Into<String>) {
        { let name: &String = &name; format!("click {name:?}") } =>
            Action::Act { find: "click", args: json!([name]), command: "click", payload: Value::Null }
    }
    /// Turn on a checkbox or switch, or choose a radio button, named by its label.
    fn check(field: impl Into<String>) {
        { let field: &String = &field; format!("check {field:?}") } =>
            Action::Act { find: "toggle", args: json!([field, true]), command: "click", payload: Value::Null }
    }
    /// Turn off a checkbox or switch, named by its label. A radio button only turns off when another
    /// is chosen, so `check` that one instead.
    fn uncheck(field: impl Into<String>) {
        { let field: &String = &field; format!("uncheck {field:?}") } =>
            Action::Act { find: "toggle", args: json!([field, false]), command: "click", payload: Value::Null }
    }
    /// Choose an option, named by its text, from a list, named by its label, as in
    /// `select("Country", "Denmark")`.
    fn select(field: impl Into<String>, option: impl Into<String>) {
        { let (field, option): (&String, &String) = (&field, &option); format!("select {option:?} from {field:?}") } =>
            Action::Select { field, option }
    }
    /// Choose a file in a file field, named by its label. A relative path starts at your
    /// application's directory.
    fn attach(field: impl Into<String>, file: impl Into<PathBuf>) {
        { let field: &String = &field; format!("attach a file to {field:?}") } =>
            Action::Attach { field, files: vec![file] }
    }

    /// Change how long the steps after this wait, for a page that needs more than the usual five
    /// seconds. They still carry on as soon as they can:
    ///
    /// ```ignore
    /// page.press("Create report").wait_up_to(1.minute()).assert_see("Your report is ready").await;
    /// ```
    fn wait_up_to(time: impl Into<ExactDuration>) {
        "wait longer".to_owned() => {
            let time: ExactDuration = time;
            Action::WaitUpTo(time.into())
        }
    }

    /// Answer OK to the alert or confirm on the page.
    fn accept_dialog() { "accept the dialog".to_owned() => Action::Send("handleDialog", json!({ "accept": true })) }
    /// Answer the prompt on the page with some text.
    fn answer_dialog(text: impl Into<String>) {
        "answer the dialog".to_owned() => { let text: String = text; Action::Send("handleDialog", json!({ "accept": true, "text": text })) }
    }
    /// Answer Cancel to the confirm or prompt on the page.
    fn dismiss_dialog() { "dismiss the dialog".to_owned() => Action::Send("handleDialog", json!({ "accept": false })) }

    /// Change the size of the page, in CSS pixels.
    fn resize(width: u32, height: u32) { "resize the page".to_owned() => resize(width, height, false) }
    /// Show the page at the size of a phone.
    fn on_mobile() { "resize the page".to_owned() => resize(390, 844, true) }
    /// Show the page as it is to someone whose device is in dark mode.
    fn in_dark_mode() {
        "turn on dark mode".to_owned() => Action::Send("cdp", json!({
            "method": "Emulation.setEmulatedMedia",
            "params": { "features": [{ "name": "prefers-color-scheme", "value": "dark" }] },
        }))
    }
    /// Save a picture of the page as a PNG.
    fn screenshot(path: impl Into<PathBuf>) {
        "take a screenshot".to_owned() => {
            let path: PathBuf = path;
            Action::Send("screenshot", json!({ "path": std::path::absolute(&path).unwrap_or(path) }))
        }
    }

    /// Assert that the page shows some text, waiting for it to appear. Text that's on the page but
    /// hidden doesn't count.
    fn assert_see(text: impl Into<String>) {
        { let text: &String = &text; format!("see {text:?}") } => Action::Ask("see", json!([text]))
    }
    /// Assert that the page doesn't show some text, waiting for it to go away.
    fn assert_dont_see(text: impl Into<String>) {
        { let text: &String = &text; format!("not see {text:?}") } => Action::Ask("dontSee", json!([text]))
    }
    /// Assert that the part of the page a CSS selector finds shows some text.
    fn assert_see_in(selector: impl Into<String>, text: impl Into<String>) {
        { let (selector, text): (&String, &String) = (&selector, &text); format!("see {text:?} in {selector:?}") } =>
            Action::Ask("seeIn", json!([selector, text]))
    }
    /// Assert the path in the address bar, waiting for the page to get there. `*` matches
    /// anything, as in `/posts/*`, and a path with a `?` is compared with its query string.
    fn assert_path_is(path: impl Into<String>) {
        { let path: &String = &path; format!("be at {path:?}") } => Action::PathIs(path)
    }
    /// Assert the page's title.
    fn assert_title(title: impl Into<String>) {
        { let title: &String = &title; format!("have the title {title:?}") } => Action::Ask("title", json!([title]))
    }
    /// Assert that something on the page matches a CSS selector.
    fn assert_visible(selector: impl Into<String>) {
        { let selector: &String = &selector; format!("show {selector:?}") } => Action::Ask("visible", json!([selector]))
    }
    /// Assert that nothing on the page matches a CSS selector, or that what does is hidden.
    fn assert_missing(selector: impl Into<String>) {
        { let selector: &String = &selector; format!("not show {selector:?}") } => Action::Ask("missing", json!([selector]))
    }
    /// Assert how many things on the page match a CSS selector.
    fn assert_count(selector: impl Into<String>, count: usize) {
        { let (selector, count): (&String, &usize) = (&selector, &count); format!("show {count} of {selector:?}") } => {
            let count: usize = count;
            Action::Ask("count", json!([selector, count]))
        }
    }
    /// Assert what's in a field, named by its label. For a list, give the chosen option's text or
    /// its value.
    fn assert_value(field: impl Into<String>, value: impl Into<String>) {
        { let (field, value): (&String, &String) = (&field, &value); format!("have {value:?} in {field:?}") } =>
            Action::Ask("value", json!([field, value]))
    }
    /// Assert that a checkbox, radio button, or switch is on.
    fn assert_checked(field: impl Into<String>) {
        { let field: &String = &field; format!("have {field:?} checked") } => Action::Ask("checked", json!([field, true]))
    }
    /// Assert that a checkbox, radio button, or switch is off.
    fn assert_not_checked(field: impl Into<String>) {
        { let field: &String = &field; format!("have {field:?} unchecked") } => Action::Ask("checked", json!([field, false]))
    }
    /// Assert that a field or button can be used.
    fn assert_enabled(name: impl Into<String>) {
        { let name: &String = &name; format!("have {name:?} enabled") } => Action::Ask("enabled", json!([name, true]))
    }
    /// Assert that a field or button can't be used.
    fn assert_disabled(name: impl Into<String>) {
        { let name: &String = &name; format!("have {name:?} disabled") } => Action::Ask("enabled", json!([name, false]))
    }
    /// Assert that nothing has gone wrong in the page's JavaScript so far.
    fn assert_no_javascript_errors() { "run without JavaScript errors".to_owned() => Action::NoJavaScriptErrors }
    /// Click something twice, named by its text.
    fn double_click(name: impl Into<String>) {
        { let name: &String = &name; format!("double click {name:?}") } => Action::Act { find: "click", args: json!([name]), command: "click", payload: json!({ "clickCount": 2 }) }
    }
    /// Open the context menu of something, named by its text.
    fn right_click(name: impl Into<String>) {
        { let name: &String = &name; format!("right click {name:?}") } => Action::Act { find: "click", args: json!([name]), command: "click", payload: json!({ "button": "right" }) }
    }
    /// Put the mouse over something, named by its text, as for a menu that opens on hover.
    fn hover(name: impl Into<String>) {
        { let name: &String = &name; format!("hover over {name:?}") } => Action::Hover(name)
    }
    /// Drag one thing onto another, each named by its text or a CSS selector.
    fn drag(from: impl Into<String>, to: impl Into<String>) {
        { let (from, to): (&String, &String) = (&from, &to); format!("drag {from:?} to {to:?}") } => Action::Drag { from, to }
    }
    /// Drag something a number of CSS pixels to the right and down. Negative numbers go left and up.
    fn drag_by(name: impl Into<String>, x: i32, y: i32) {
        { let name: &String = &name; format!("drag {name:?}") } => Action::DragBy { name, offset: [x, y] }
    }
    /// Empty a field, named by its label.
    fn clear(field: impl Into<String>) {
        { let field: &String = &field; format!("clear {field:?}") } => Action::Act { find: "fill", args: json!([field, ""]), command: "fill", payload: json!({ "text": "" }) }
    }
    /// Scroll until something, named by its text, is in the middle of the page.
    fn scroll_to(name: impl Into<String>) {
        { let name: &String = &name; format!("scroll to {name:?}") } => Action::Ask("scrollTo", json!([name]))
    }
    /// Assert that the part of the page a CSS selector finds doesn't show some text.
    fn assert_dont_see_in(selector: impl Into<String>, text: impl Into<String>) {
        { let (selector, text): (&String, &String) = (&selector, &text); format!("not see {text:?} in {selector:?}") } => Action::Ask("dontSeeIn", json!([selector, text]))
    }
    /// Assert that the part of the page a CSS selector finds says something.
    fn assert_see_anything_in(selector: impl Into<String>) {
        { let selector: &String = &selector; format!("see anything in {selector:?}") } => Action::Ask("seeAnythingIn", json!([selector]))
    }
    /// Assert that the part of the page a CSS selector finds says nothing.
    fn assert_see_nothing_in(selector: impl Into<String>) {
        { let selector: &String = &selector; format!("see nothing in {selector:?}") } => Action::Ask("seeNothingIn", json!([selector]))
    }
    /// Assert that the page has a link with this name.
    fn assert_see_link(text: impl Into<String>) {
        { let text: &String = &text; format!("see the link {text:?}") } => Action::Ask("seeLink", json!([text, true]))
    }
    /// Assert that the page doesn't have a link with this name.
    fn assert_dont_see_link(text: impl Into<String>) {
        { let text: &String = &text; format!("not see the link {text:?}") } => Action::Ask("seeLink", json!([text, false]))
    }
    /// Assert that the page doesn't stay at a path.
    fn assert_path_is_not(path: impl Into<String>) {
        { let path: &String = &path; format!("not be at {path:?}") } => Action::Compare { part: "path", comparison: "isNot", expected: path }
    }
    /// Assert what the path begins with.
    fn assert_path_begins_with(prefix: impl Into<String>) {
        { let prefix: &String = &prefix; format!("be under {prefix:?}") } => Action::Compare { part: "path", comparison: "beginsWith", expected: prefix }
    }
    /// Assert what the path ends with.
    fn assert_path_ends_with(suffix: impl Into<String>) {
        { let suffix: &String = &suffix; format!("be at a path ending {suffix:?}") } => Action::Compare { part: "path", comparison: "endsWith", expected: suffix }
    }
    /// Assert that the path contains some text.
    fn assert_path_contains(part: impl Into<String>) {
        { let part: &String = &part; format!("be at a path with {part:?}") } => Action::Compare { part: "path", comparison: "contains", expected: part }
    }
    /// Assert the whole address, which may be a path or one of the application's own links.
    fn assert_url_is(url: impl Into<String>) {
        { let url: &String = &url; format!("be at {url:?}") } => Action::Compare { part: "URL", comparison: "is", expected: url }
    }
    /// Assert the part of the address after "#".
    fn assert_fragment_is(fragment: impl Into<String>) {
        { let fragment: &String = &fragment; format!("have the fragment {fragment:?}") } => Action::Compare { part: "fragment", comparison: "is", expected: fragment }
    }
    /// Assert that the part of the address after "#" is something else.
    fn assert_fragment_is_not(fragment: impl Into<String>) {
        { let fragment: &String = &fragment; format!("not have the fragment {fragment:?}") } => Action::Compare { part: "fragment", comparison: "isNot", expected: fragment }
    }
    /// Assert what the part of the address after "#" begins with.
    fn assert_fragment_begins_with(prefix: impl Into<String>) {
        { let prefix: &String = &prefix; format!("have a fragment beginning {prefix:?}") } => Action::Compare { part: "fragment", comparison: "beginsWith", expected: prefix }
    }
    /// Assert that the page's title contains some text.
    fn assert_title_contains(text: impl Into<String>) {
        { let text: &String = &text; format!("have a title with {text:?}") } => Action::Compare { part: "title", comparison: "contains", expected: text }
    }
    /// Assert that the query string has a name, with any value.
    fn assert_query_string_present(name: impl Into<String>) {
        { let name: &String = &name; format!("have {name:?} in the query string") } => Action::Ask("query", json!([name, Value::Null, true]))
    }
    /// Assert that the query string has a name set to a value.
    fn assert_query_string_has(name: impl Into<String>, value: impl Into<String>) {
        { let (name, value): (&String, &String) = (&name, &value); format!("have {name:?} set to {value:?} in the query string") } => Action::Ask("query", json!([name, value, true]))
    }
    /// Assert that the query string doesn't have a name.
    fn assert_query_string_missing(name: impl Into<String>) {
        { let name: &String = &name; format!("not have {name:?} in the query string") } => Action::Ask("query", json!([name, Value::Null, false]))
    }
    /// Assert an attribute of what a CSS selector finds.
    fn assert_attribute(selector: impl Into<String>, name: impl Into<String>, value: impl Into<String>) {
        { let (selector, name): (&String, &String) = (&selector, &name); format!("check the {} of {selector:?}", name) } => Action::Ask("attribute", json!([selector, name, "is", value]))
    }
    /// Assert that an attribute contains some text.
    fn assert_attribute_contains(selector: impl Into<String>, name: impl Into<String>, value: impl Into<String>) {
        { let (selector, name): (&String, &String) = (&selector, &name); format!("check the {} of {selector:?}", name) } => Action::Ask("attribute", json!([selector, name, "contains", value]))
    }
    /// Assert that an attribute doesn't contain some text.
    fn assert_attribute_doesnt_contain(selector: impl Into<String>, name: impl Into<String>, value: impl Into<String>) {
        { let (selector, name): (&String, &String) = (&selector, &name); format!("check the {} of {selector:?}", name) } => Action::Ask("attribute", json!([selector, name, "lacks", value]))
    }
    /// Assert that what a CSS selector finds doesn't have an attribute.
    fn assert_attribute_missing(selector: impl Into<String>, name: impl Into<String>) {
        { let (selector, name): (&String, &String) = (&selector, &name); format!("check the {} of {selector:?}", name) } => Action::Ask("attribute", json!([selector, name, "missing", ""]))
    }
    /// Assert an "aria-" attribute.
    fn assert_aria_attribute(selector: impl Into<String>, name: impl Into<String>, value: impl Into<String>) {
        { let (selector, name): (&String, &String) = (&selector, &name); format!("check the aria-{name} of {selector:?}") } => Action::Ask("attribute", json!([selector, format!("aria-{name}"), "is", value]))
    }
    /// Assert a "data-" attribute.
    fn assert_data_attribute(selector: impl Into<String>, name: impl Into<String>, value: impl Into<String>) {
        { let (selector, name): (&String, &String) = (&selector, &name); format!("check the data-{name} of {selector:?}") } => Action::Ask("attribute", json!([selector, format!("data-{name}"), "is", value]))
    }
    /// Assert that the page has something a CSS selector finds, hidden or not.
    fn assert_present(selector: impl Into<String>) {
        { let selector: &String = &selector; format!("have {selector:?}") } => Action::Ask("present", json!([selector, true]))
    }
    /// Assert that the page has nothing a CSS selector finds, even hidden.
    fn assert_not_present(selector: impl Into<String>) {
        { let selector: &String = &selector; format!("not have {selector:?}") } => Action::Ask("present", json!([selector, false]))
    }
    /// Assert that a field has the focus.
    fn assert_focused(field: impl Into<String>) {
        { let field: &String = &field; format!("focus {field:?}") } => Action::Ask("focused", json!([field, true]))
    }
    /// Assert that a field doesn't have the focus.
    fn assert_not_focused(field: impl Into<String>) {
        { let field: &String = &field; format!("leave {field:?}") } => Action::Ask("focused", json!([field, false]))
    }
    /// Assert that an option, named by its text or value, is chosen in a list.
    fn assert_selected(field: impl Into<String>, option: impl Into<String>) {
        { let (field, option): (&String, &String) = (&field, &option); format!("have {option:?} selected in {field:?}") } => Action::Ask("selected", json!([field, option, true]))
    }
    /// Assert that an option isn't chosen in a list.
    fn assert_not_selected(field: impl Into<String>, option: impl Into<String>) {
        { let (field, option): (&String, &String) = (&field, &option); format!("not have {option:?} selected in {field:?}") } => Action::Ask("selected", json!([field, option, false]))
    }
    /// Assert that a field holds something else.
    fn assert_value_is_not(field: impl Into<String>, value: impl Into<String>) {
        { let (field, value): (&String, &String) = (&field, &value); format!("have something other than {value:?} in {field:?}") } => Action::Ask("valueIsNot", json!([field, value]))
    }
    /// Assert that a checkbox is neither on nor off.
    fn assert_indeterminate(field: impl Into<String>) {
        { let field: &String = &field; format!("have {field:?} indeterminate") } => Action::Ask("indeterminate", json!([field]))
    }
    /// Assert that the page's HTML has some text.
    fn assert_source_has(html: impl Into<String>) {
        { let html: &String = &html; format!("have {html:?} in its HTML") } => Action::Ask("source", json!([html, true]))
    }
    /// Assert that the page's HTML doesn't have some text.
    fn assert_source_missing(html: impl Into<String>) {
        { let html: &String = &html; format!("not have {html:?} in its HTML") } => Action::Ask("source", json!([html, false]))
    }
    /// Assert that a JavaScript expression comes to be a value, as in
    /// `assert_script("document.querySelectorAll('li').length", 3)`.
    fn assert_script(javascript: impl Into<String>, expected: impl Into<Value>) {
        { let javascript: &String = &javascript; format!("have {javascript:?} return what's expected") } => Action::Script { javascript, expected }
    }
    /// Assert that every picture on the page loaded.
    fn assert_no_broken_images() {
        "show every image".to_owned() => Action::Ask("noBrokenImages", json!([]))
    }
    /// Assert that the page has written nothing to the console.
    fn assert_no_console_logs() {
        "run without console logs".to_owned() => Action::NoConsoleLogs
    }
    /// Assert that nothing was written to the console, including errors.
    fn assert_no_smoke() {
        "run without smoke".to_owned() => Action::NoSmoke
    }
    /// Assert that an alert, confirm, or prompt with this message opens. Answer it with
    /// `accept_dialog`, `answer_dialog`, or `dismiss_dialog`.
    fn assert_dialog_opened(message: impl Into<String>) {
        { let message: &String = &message; format!("see the dialog {message:?}") } => Action::DialogOpened(message)
    }
    /// Cut the browser off from the network.
    fn offline() {
        "go offline".to_owned() => Action::Network { offline: true }
    }
    /// Connect the browser again.
    fn online() {
        "go online".to_owned() => Action::Network { offline: false }
    }
    /// Hold "shift", "control", "alt", or "meta" down until `release_key`, for the clicks in between.
    fn hold_key(key: impl Into<String>) {
        { let key: &String = &key; format!("hold {key:?}") } => Action::Key { name: key, down: true }
    }
    /// Let go of a key that `hold_key` is holding.
    fn release_key(key: impl Into<String>) {
        { let key: &String = &key; format!("release {key:?}") } => Action::Key { name: key, down: false }
    }
    /// Assert that the browser has a cookie.
    fn assert_has_cookie(name: impl Into<String>) {
        { let name: &String = &name; format!("have the cookie {name:?}") } => Action::Cookie { name, present: true }
    }
    /// Assert that the browser doesn't have a cookie.
    fn assert_cookie_missing(name: impl Into<String>) {
        { let name: &String = &name; format!("not have the cookie {name:?}") } => Action::Cookie { name, present: false }
    }
    /// Assert that the page has no serious problems for people who use a screen reader or keyboard,
    /// such as a field with no label or text that's hard to read.
    fn assert_no_accessibility_issues() {
        "pass the accessibility checks".to_owned() => Action::Accessible
    }
    /// Assert that the page looks just like the picture at `path`. The first run saves that picture, so
    /// look at it and commit it. In CI, a missing picture fails.
    fn assert_screenshot_matches(path: impl Into<PathBuf>) {
        { let path: &PathBuf = &path; format!("match the screenshot {:?}", path.display()) } => Action::ScreenshotMatches(path)
    }
}

fn resize(width: u32, height: u32, mobile: bool) -> Action {
    Action::Send(
        "cdp",
        json!({
            "method": "Emulation.setDeviceMetricsOverride",
            "params": { "width": width, "height": height, "deviceScaleFactor": 1, "mobile": mobile },
        }),
    )
}

impl Steps {
    #[track_caller]
    fn then(mut self, what: String, action: Action) -> Self {
        self.steps.push(Step {
            what,
            scopes: self.scopes.clone(),
            frames: self.frames.clone(),
            setting: false,
            location: Location::caller(),
            action,
        });
        self
    }

    /// Browse as a logged-in user, as a test request's `acting_as` does:
    ///
    /// ```ignore
    /// app.visit("/dashboard").acting_as(&user).assert_see("Hello, Taylor").await;
    /// ```
    ///
    /// The user applies to every step of the chain, and those after it. It isn't kept in the
    /// session, so logging out doesn't end it. To test that, log in through your own form.
    pub fn acting_as<U: Authenticatable>(mut self, user: &U) -> Self {
        let user = user.clone();
        self.extend.push(Arc::new(move |extensions| {
            RequestUser::insert(extensions, user.clone())
        }));
        self
    }

    /// Choose several files in a file field that takes more than one, as in
    /// `attach_many("Photos", ["a.png", "b.png"])`.
    #[track_caller]
    pub fn attach_many<P: Into<PathBuf>>(self, field: impl Into<String>, files: impl IntoIterator<Item = P>) -> Self {
        let field = field.into();
        let files = files.into_iter().map(Into::into).collect();

        self.then(format!("attach files to {field:?}"), Action::Attach { field, files })
    }

    /// Type into a field or element key by key, after what's already there. Put special keys in
    /// braces, as in `keys("Search", ["laravel", "{enter}"])`.
    #[track_caller]
    pub fn keys<K: AsRef<str>>(self, field: impl Into<String>, keys: impl IntoIterator<Item = K>) -> Self {
        let field = field.into();
        let keys: Vec<String> = keys.into_iter().map(|key| key.as_ref().to_owned()).collect();

        self.then(
            format!("type into {field:?}"),
            Action::Act {
                find: "element",
                args: json!([field]),
                command: "keys",
                payload: json!({ "keys": keys }),
            },
        )
    }

    /// Take steps inside one part of the page, found by a CSS selector, so "Delete" means the
    /// button in that part:
    ///
    /// ```ignore
    /// page.within("#post-7", |post| post.press("Delete")).await;
    /// ```
    #[track_caller]
    pub fn within(mut self, selector: impl Into<String>, steps: impl FnOnce(Self) -> Self) -> Self {
        let selector = selector.into();
        self.scopes.push(selector.clone());

        let mut after = steps(self.then(format!("look within {selector:?}"), Action::Ask("scope", json!([]))));
        after.scopes.pop();
        after
    }

    /// Show the page as a phone or tablet would: its size, touch screen, and user agent.
    #[track_caller]
    pub fn on(self, device: Device) -> Self {
        let what = "use the device".to_owned();

        self.set_up(what, Action::Device(device))
    }

    /// Change what the browser says it is.
    #[track_caller]
    pub fn user_agent(self, user_agent: impl Into<String>) -> Self {
        let user_agent: String = user_agent.into();
        let what = "change the user agent".to_owned();

        self.set_up(what, Action::UserAgent(user_agent))
    }

    /// Change the browser's language and region, such as "da-DK".
    #[track_caller]
    pub fn locale(self, locale: impl Into<String>) -> Self {
        let locale: String = locale.into();
        let what = {
            let locale: &String = &locale;
            format!("use the locale {locale:?}")
        };

        self.set_up(what, Action::Locale(locale))
    }

    /// Change the browser's time zone, such as "Europe/Copenhagen".
    #[track_caller]
    pub fn timezone(self, timezone: impl Into<String>) -> Self {
        let timezone: String = timezone.into();
        let what = {
            let timezone: &String = &timezone;
            format!("use the time zone {timezone:?}")
        };

        self.set_up(
            what,
            Action::Send(
                "cdp",
                json!({ "method": "Emulation.setTimezoneOverride", "params": { "timezoneId": timezone } }),
            ),
        )
    }

    /// Put the browser somewhere, and let the page ask where it is.
    #[track_caller]
    pub fn geolocation(self, latitude: f64, longitude: f64) -> Self {
        let what = "set the location".to_owned();

        self.set_up(what, Action::Geolocation(latitude, longitude))
    }

    /// Give the browser a cookie for the application.
    #[track_caller]
    pub fn set_cookie(self, name: impl Into<String>, value: impl Into<String>) -> Self {
        let name: String = name.into();
        let value: String = value.into();
        let what = {
            let name: &String = &name;
            format!("set the cookie {name:?}")
        };

        self.set_up(what, Action::SetCookie(name, value))
    }

    /// Run steps inside an iframe, found by a CSS selector:
    ///
    /// ```ignore
    /// page.within_frame("#payment", |frame| frame.fill("Card number", "4242424242424242")).await;
    /// ```
    #[track_caller]
    pub fn within_frame(mut self, selector: impl Into<String>, steps: impl FnOnce(Self) -> Self) -> Self {
        let selector = selector.into();
        let what = format!("look within the frame {selector:?}");
        let outside = std::mem::take(&mut self.scopes);
        self.frames.push(selector);

        let mut after = steps(self.then(what, Action::Ask("scope", json!([]))));
        after.frames.pop();
        after.scopes = outside;
        after
    }

    /// Run steps in a window or tab that the page opened itself, such as to sign in or pay, then
    /// close it:
    ///
    /// ```ignore
    /// page.press("Sign in with GitHub").within_popup(|popup| popup.press("Authorize")).await;
    /// ```
    #[track_caller]
    pub fn within_popup(mut self, steps: impl FnOnce(Self) -> Self) -> Self {
        let outside = (std::mem::take(&mut self.scopes), std::mem::take(&mut self.frames));

        let mut after = steps(self.then("look within the popup".to_owned(), Action::OpenPopup));
        after = after.then("close the popup".to_owned(), Action::ClosePopup);
        (after.scopes, after.frames) = outside;
        after
    }

    /// Add a step that sets the browser up. Straight after a visit that opens the browser, it goes
    /// before it, so the first request already has it.
    #[track_caller]
    fn set_up(mut self, what: String, action: Action) -> Self {
        let opening = matches!(self.on, On::Application(_))
            && self
                .steps
                .iter()
                .all(|step| step.setting || matches!(step.action, Action::Visit(_)));
        let visit = self
            .steps
            .iter()
            .position(|step| matches!(step.action, Action::Visit(_)));
        let position = visit.filter(|_| opening).unwrap_or(self.steps.len());

        self = self.then(what, action);
        let mut step = self.steps.pop().expect("a step was just added");
        step.setting = true;
        self.steps.insert(position, step);
        self
    }

    async fn run(self) -> Page {
        let first = self.steps.first().map_or_else(Location::caller, |step| step.location);
        let page = match self.on {
            On::Page(page) => page,
            On::Application(application) => Page::open(application)
                .await
                .unwrap_or_else(|error| panic!("browser: {error}\n\nat {first}")),
        };
        for extend in self.extend {
            page.tab.server.extend(extend);
        }
        for step in &self.steps {
            let taken = match page.enter(&step.frames).await {
                Ok(()) => page.take(step).await,
                Err(problem) => Err(problem),
            };
            if let Err(problem) = taken {
                page.fail(&step.what, problem, step.location).await;
            }
        }
        page.leave_frames();

        page
    }
}

impl IntoFuture for Steps {
    type Output = Page;
    type IntoFuture = Pin<Box<dyn Future<Output = Page> + Send>>;

    fn into_future(self) -> Self::IntoFuture {
        Box::pin(self.run())
    }
}

/// Why a step couldn't be done, and what was on the page instead.
struct Problem {
    message: String,
    seen: Option<Vec<String>>,
}

impl From<String> for Problem {
    fn from(message: String) -> Self {
        Self { message, seen: None }
    }
}

impl Page {
    async fn open(application: Application) -> Result<Self, String> {
        let connection = Connection::open(TIMEOUT).await?;
        let server = Server::start(application).await?;

        Ok(Self {
            tab: Arc::new(Tab {
                connection: Mutex::new(connection),
                server,
                console: SyncMutex::default(),
                emulated: SyncMutex::default(),
                frame: SyncMutex::default(),
            }),
        })
    }

    fn steps(&self) -> Steps {
        Steps {
            on: On::Page(self.clone()),
            extend: Vec::new(),
            steps: Vec::new(),
            scopes: Vec::new(),
            frames: Vec::new(),
        }
    }

    /// Browse as a logged-in user from here on. See [`Steps::acting_as`].
    pub fn acting_as<U: Authenticatable>(&self, user: &U) -> Steps {
        self.steps().acting_as(user)
    }

    /// Choose several files in a file field. See [`Steps::attach_many`].
    #[track_caller]
    pub fn attach_many<P: Into<PathBuf>>(&self, field: impl Into<String>, files: impl IntoIterator<Item = P>) -> Steps {
        self.steps().attach_many(field, files)
    }

    /// Type into a field or element key by key. See [`Steps::keys`].
    #[track_caller]
    pub fn keys<K: AsRef<str>>(&self, field: impl Into<String>, keys: impl IntoIterator<Item = K>) -> Steps {
        self.steps().keys(field, keys)
    }

    /// Take steps inside one part of the page. See [`Steps::within`].
    #[track_caller]
    pub fn within(&self, selector: impl Into<String>, steps: impl FnOnce(Steps) -> Steps) -> Steps {
        self.steps().within(selector, steps)
    }

    /// Show the page as a phone or tablet would: its size, touch screen, and user agent.
    #[track_caller]
    pub fn on(&self, device: Device) -> Steps {
        self.steps().on(device)
    }

    /// Change what the browser says it is.
    #[track_caller]
    pub fn user_agent(&self, user_agent: impl Into<String>) -> Steps {
        self.steps().user_agent(user_agent)
    }

    /// Change the browser's language and region, such as "da-DK".
    #[track_caller]
    pub fn locale(&self, locale: impl Into<String>) -> Steps {
        self.steps().locale(locale)
    }

    /// Change the browser's time zone, such as "Europe/Copenhagen".
    #[track_caller]
    pub fn timezone(&self, timezone: impl Into<String>) -> Steps {
        self.steps().timezone(timezone)
    }

    /// Put the browser somewhere, and let the page ask where it is.
    #[track_caller]
    pub fn geolocation(&self, latitude: f64, longitude: f64) -> Steps {
        self.steps().geolocation(latitude, longitude)
    }

    /// Give the browser a cookie for the application.
    #[track_caller]
    pub fn set_cookie(&self, name: impl Into<String>, value: impl Into<String>) -> Steps {
        self.steps().set_cookie(name, value)
    }

    /// Run steps inside an iframe. See [`Steps::within_frame`].
    #[track_caller]
    pub fn within_frame(&self, selector: impl Into<String>, steps: impl FnOnce(Steps) -> Steps) -> Steps {
        self.steps().within_frame(selector, steps)
    }

    /// Run steps in a window or tab that the page opened. See [`Steps::within_popup`].
    #[track_caller]
    pub fn within_popup(&self, steps: impl FnOnce(Steps) -> Steps) -> Steps {
        self.steps().within_popup(steps)
    }

    /// The address of the page.
    #[track_caller]
    pub fn url(&self) -> impl Future<Output = String> + Send + '_ {
        let location = Location::caller();

        async move {
            match self.send("url", Value::Null).await {
                Ok(url) => url.as_str().unwrap_or_default().to_owned(),
                Err(error) => self.fail("read the URL", error.into(), location).await,
            }
        }
    }

    /// The text that the first element matching a CSS selector shows.
    #[track_caller]
    pub fn text(&self, selector: impl Into<String>) -> impl Future<Output = String> + Send + '_ {
        let (selector, location) = (selector.into(), Location::caller());

        async move {
            match self.ask("text", &json!([selector]), &[]).await {
                Ok(text) => text.as_str().unwrap_or_default().to_owned(),
                Err(problem) => self.fail(&format!("read {selector:?}"), problem, location).await,
            }
        }
    }

    /// Run JavaScript in the page, and return its value:
    ///
    /// ```ignore
    /// assert_eq!(page.script("document.querySelectorAll('li').length").await, 3);
    /// ```
    #[track_caller]
    pub fn script(&self, javascript: impl Into<String>) -> impl Future<Output = Value> + Send + '_ {
        let (javascript, location) = (javascript.into(), Location::caller());

        async move {
            match self.send("evaluate", json!({ "expression": javascript })).await {
                Ok(value) => value,
                Err(error) => self.fail("run the script", error.into(), location).await,
            }
        }
    }

    /// What's in a field, named by its label.
    #[track_caller]
    pub fn value(&self, field: impl Into<String>) -> impl Future<Output = String> + Send + '_ {
        let field = field.into();

        self.read(format!("read {field:?}"), "valueOfField", json!([field]))
    }

    /// An attribute of the first thing a CSS selector finds, or "" if it hasn't got it.
    #[track_caller]
    pub fn attribute(
        &self,
        selector: impl Into<String>,
        name: impl Into<String>,
    ) -> impl Future<Output = String> + Send + '_ {
        let (selector, name) = (selector.into(), name.into());

        self.read(format!("read {selector:?}"), "attributeOf", json!([selector, name]))
    }

    /// The page's HTML.
    #[track_caller]
    pub fn content(&self) -> impl Future<Output = String> + Send + '_ {
        let content = self.script("document.documentElement.outerHTML");

        async move { content.await.as_str().unwrap_or_default().to_owned() }
    }

    /// The page's title.
    #[track_caller]
    pub fn title(&self) -> impl Future<Output = String> + Send + '_ {
        let title = self.script("document.title");

        async move { title.await.as_str().unwrap_or_default().to_owned() }
    }

    /// A cookie's value as the browser has it, or "" if there's no such cookie.
    #[track_caller]
    pub fn cookie(&self, name: impl Into<String>) -> impl Future<Output = String> + Send + '_ {
        let (name, location) = (name.into(), Location::caller());

        async move {
            match self.cookies().await {
                Ok(cookies) => cookies
                    .into_iter()
                    .find(|(cookie, _)| *cookie == name)
                    .map(|(_, value)| value)
                    .unwrap_or_default(),
                Err(error) => self.fail("read the cookies", error.into(), location).await,
            }
        }
    }

    /// The name and value of each cookie the browser has.
    async fn cookies(&self) -> Result<Vec<(String, String)>, String> {
        let cookies = self.send("cookies", Value::Null).await?;
        let text = |cookie: &Value, key: &str| cookie[key].as_str().unwrap_or_default().to_owned();

        Ok(cookies
            .as_array()
            .into_iter()
            .flatten()
            .map(|cookie| (text(cookie, "name"), text(cookie, "value")))
            .collect())
    }

    async fn cdp(&self, method: &str, params: Value) -> Result<(), String> {
        self.send("cdp", json!({ "method": method, "params": params })).await?;

        Ok(())
    }

    /// Send the user agent and language together, as Chrome takes them.
    async fn identify(&self) -> Result<(), String> {
        let (user_agent, locale) = {
            let emulated = self.tab.emulated.lock().unwrap_or_else(PoisonError::into_inner);
            (emulated.user_agent.clone(), emulated.locale.clone())
        };
        let user_agent = match user_agent {
            Some(user_agent) => json!(user_agent),
            None => {
                self.send("evaluate", json!({ "expression": "navigator.userAgent" }))
                    .await?
            }
        };
        let mut params = json!({ "userAgent": user_agent });
        if let Some(locale) = locale {
            params["acceptLanguage"] = json!(locale);
        }

        self.cdp("Emulation.setUserAgentOverride", params).await
    }

    fn emulate(&self, change: impl FnOnce(&mut Emulated)) {
        change(&mut self.tab.emulated.lock().unwrap_or_else(PoisonError::into_inner));
    }

    fn leave_frames(&self) {
        *self.tab.frame.lock().unwrap_or_else(PoisonError::into_inner) = None;
    }

    /// Point the commands that follow at the innermost of these iframes.
    async fn enter(&self, frames: &[String]) -> Result<(), Problem> {
        self.leave_frames();

        for selector in frames {
            let handle = self.ask("frame", &json!([selector]), &[]).await?;
            let id = self.send("contentFrame", json!({ "selector": handle })).await?;
            if id.is_null() {
                return Err(format!("{selector:?} isn't a frame").into());
            }
            *self.tab.frame.lock().unwrap_or_else(PoisonError::into_inner) = id.as_str().map(str::to_owned);
        }

        Ok(())
    }

    async fn accessible(&self) -> Result<(), Problem> {
        let script = accessibility::script().await?;
        self.send("evaluate", json!({ "expression": format!("{script};void 0") }))
            .await?;
        let issues = self
            .send("evaluate", json!({ "expression": accessibility::CHECK }))
            .await?;
        let issues: Vec<&str> = issues
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .collect();

        if issues.is_empty() {
            Ok(())
        } else {
            Err(issues.join("\n").into())
        }
    }

    async fn screenshot_matches(&self, path: &Path) -> Result<(), Problem> {
        let expected = std::fs::read(path).ok();
        if expected.is_none() && (path.exists() || std::env::var_os("CI").is_some()) {
            return Err(
                "there's no picture to compare with. Run the test on your machine to save it, then commit it"
                    .to_owned()
                    .into(),
            );
        }
        self.send("evaluate", json!({ "expression": STILL })).await?;
        let result = match expected {
            Some(expected) => self.compare_screenshots(&expected).await,
            None => {
                let path = std::path::absolute(path).unwrap_or_else(|_| path.to_owned());
                self.send("screenshot", json!({ "path": path })).await?;
                Ok(())
            }
        };
        self.send(
            "evaluate",
            json!({ "expression": "document.getElementById('__still')?.remove()" }),
        )
        .await?;

        result
    }

    async fn compare_screenshots(&self, expected: &[u8]) -> Result<(), Problem> {
        let mut actual = screenshot_path().into_os_string().to_string_lossy().into_owned();
        actual.truncate(actual.len() - ".png".len());
        actual.push_str("-actual.png");
        let deadline = Instant::now() + self.tab.connection.lock().await.timeout;

        loop {
            self.send("screenshot", json!({ "path": actual })).await?;
            let picture = std::fs::read(&actual).map_err(|error| error.to_string())?;
            let pictures = json!([STANDARD.encode(expected), STANDARD.encode(picture)]);
            let difference = self.ask("compareImages", &pictures, &[]).await?;
            let difference = difference.as_str().unwrap_or_default();

            if difference.is_empty() {
                let _ = std::fs::remove_file(&actual);
                return Ok(());
            }
            if Instant::now() > deadline {
                return Err(format!("{difference}\n\nWhat it looks like now: {actual}").into());
            }
        }
    }

    #[track_caller]
    fn read(&self, what: String, question: &'static str, args: Value) -> impl Future<Output = String> + Send + '_ {
        let location = Location::caller();

        async move {
            match self.ask(question, &args, &[]).await {
                Ok(value) => value.as_str().unwrap_or_default().to_owned(),
                Err(problem) => self.fail(&what, problem, location).await,
            }
        }
    }

    async fn send(&self, command: &str, mut payload: Value) -> Result<Value, String> {
        let frame = self.tab.frame.lock().unwrap_or_else(PoisonError::into_inner).clone();
        if let Some(frame) = frame
            && [
                "evaluate",
                "point",
                "click",
                "fill",
                "keys",
                "drag",
                "setFiles",
                "contentFrame",
            ]
            .contains(&command)
        {
            payload["frame"] = json!(frame);
        }

        self.tab.connection.lock().await.send(command, payload).await
    }

    async fn take(&self, step: &Step) -> Result<(), Problem> {
        match &step.action {
            Action::Visit(path) => {
                self.open_url(&self.tab.server.address(path)).await?;
            }
            Action::Refresh => {
                let url = self.send("url", Value::Null).await?;
                self.open_url(url.as_str().unwrap_or_default()).await?;
            }
            Action::Send(command, payload) => {
                self.send(command, payload.clone()).await?;
            }
            Action::Act {
                find,
                args,
                command,
                payload,
            } => {
                self.act(find, args, command, payload, &step.scopes).await?;
            }
            Action::Select { field, option } => {
                if self
                    .act("select", &json!([field, option]), "click", &Value::Null, &step.scopes)
                    .await?
                {
                    self.act("option", &json!([option]), "click", &Value::Null, &step.scopes)
                        .await?;
                }
            }
            Action::Attach { field, files } => {
                let mut paths = Vec::new();
                for file in files {
                    let path = std::path::absolute(file).unwrap_or_else(|_| file.clone());
                    if !path.is_file() {
                        return Err(format!("there's no file at {}", path.display()).into());
                    }
                    paths.push(path);
                }
                self.act(
                    "file",
                    &json!([field]),
                    "setFiles",
                    &json!({ "files": paths }),
                    &step.scopes,
                )
                .await?;
            }
            Action::Ask(question, args) => {
                self.ask(question, args, &step.scopes).await?;
            }
            Action::PathIs(path) => {
                self.ask("pathIs", &json!([self.tab.server.path(path)]), &step.scopes)
                    .await?;
            }
            Action::WaitUpTo(timeout) => self.tab.connection.lock().await.timeout = *timeout,
            Action::NoJavaScriptErrors => self.no_javascript_errors().await?,
            Action::NoConsoleLogs => self.no_console_logs().await?,
            Action::NoSmoke => {
                self.no_javascript_errors().await?;
                self.no_console_logs().await?;
            }
            Action::Hover(name) => {
                let element = self.element(name, &step.scopes).await?;
                let point = self.send("point", json!({ "selector": element })).await?;
                let params = json!({ "type": "mouseMoved", "x": point["x"], "y": point["y"] });
                self.send("cdp", json!({ "method": "Input.dispatchMouseEvent", "params": params }))
                    .await?;
            }
            Action::Drag { from, to } => {
                let source = self.element(from, &step.scopes).await?;
                let target = self.element(to, &step.scopes).await?;
                self.send("drag", json!({ "selector": source, "target": target }))
                    .await?;
            }
            Action::DragBy { name, offset } => {
                let element = self.element(name, &step.scopes).await?;
                self.send("drag", json!({ "selector": element, "offset": offset }))
                    .await?;
            }
            Action::Compare {
                part,
                comparison,
                expected,
            } => {
                let server = &self.tab.server;
                let expected = match *part {
                    "path" => server.path(expected),
                    "URL" => server.address(expected),
                    _ => expected.clone(),
                };
                self.ask("compare", &json!([part, comparison, expected]), &step.scopes)
                    .await?;
            }
            Action::Script { javascript, expected } => {
                self.ask_with("script", &json!([expected]), &step.scopes, javascript)
                    .await?;
            }
            Action::DialogOpened(message) => self.dialog_opened(message).await?,
            Action::Device(device) => {
                let (width, height, scale, user_agent) = device.screen();
                let size = json!({ "width": width, "height": height, "deviceScaleFactor": scale, "mobile": true });
                self.cdp("Emulation.setDeviceMetricsOverride", size).await?;
                self.cdp("Emulation.setTouchEmulationEnabled", json!({ "enabled": true }))
                    .await?;
                self.emulate(|emulated| emulated.user_agent = Some(user_agent.to_owned()));
                self.identify().await?;
            }
            Action::UserAgent(user_agent) => {
                self.emulate(|emulated| emulated.user_agent = Some(user_agent.clone()));
                self.identify().await?;
            }
            Action::Locale(locale) => {
                self.cdp("Emulation.setLocaleOverride", json!({})).await?;
                self.cdp("Emulation.setLocaleOverride", json!({ "locale": locale }))
                    .await?;
                self.emulate(|emulated| emulated.locale = Some(locale.clone()));
                self.identify().await?;
            }
            Action::Geolocation(latitude, longitude) => {
                self.send("grantPermissions", json!({ "permissions": ["geolocation"] }))
                    .await?;
                let place = json!({ "latitude": latitude, "longitude": longitude, "accuracy": 1 });
                self.cdp("Emulation.setGeolocationOverride", place).await?;
            }
            Action::SetCookie(name, value) => {
                let cookie = json!({ "name": name, "value": value, "url": self.tab.server.url() });
                self.cdp("Network.setCookie", cookie).await?;
            }
            Action::Network { offline } => {
                self.cdp("Network.enable", json!({})).await?;
                let conditions =
                    json!({ "offline": offline, "latency": 0, "downloadThroughput": -1, "uploadThroughput": -1 });
                self.cdp("Network.emulateNetworkConditions", conditions).await?;
            }
            Action::Key { name, down } => {
                let Some((bit, code, key)) = modifier(name) else {
                    return Err(Problem {
                        message: format!("there's no key to hold called {name:?}"),
                        seen: Some(["alt", "control", "meta", "shift"].map(str::to_owned).to_vec()),
                    });
                };
                let mut held = 0;
                self.emulate(|emulated| {
                    emulated.modifiers = if *down {
                        emulated.modifiers | bit
                    } else {
                        emulated.modifiers & !bit
                    };
                    held = emulated.modifiers;
                });
                let event = json!({
                    "type": if *down { "rawKeyDown" } else { "keyUp" },
                    "key": key,
                    "code": format!("{key}Left"),
                    "windowsVirtualKeyCode": code,
                    "modifiers": held,
                });
                self.cdp("Input.dispatchKeyEvent", event).await?;
            }
            Action::Cookie { name, present } => {
                let names: Vec<String> = self.cookies().await?.into_iter().map(|(name, _)| name).collect();
                match (names.contains(name), present) {
                    (false, true) => {
                        return Err(Problem {
                            message: format!("there's no cookie {name:?}"),
                            seen: Some(names),
                        });
                    }
                    (true, false) => return Err(format!("there's a cookie {name:?}").into()),
                    _ => {}
                }
            }
            Action::Accessible => self.accessible().await?,
            Action::OpenPopup => {
                let popup = self.send("popup", Value::Null).await?;
                self.tab.connection.lock().await.popup = Some(popup);
            }
            Action::ClosePopup => {
                let popup = self.tab.connection.lock().await.popup.take();
                self.send("release", json!({ "page": popup })).await?;
            }
            Action::ScreenshotMatches(path) => self.screenshot_matches(path).await?,
        }

        Ok(())
    }

    async fn open_url(&self, url: &str) -> Result<(), Problem> {
        // Chrome only scrolls when it's sent to a "#section" of the page that's open, so that's
        // reloaded.
        if url.contains('#') && self.ask("moveTo", &json!([url]), &[]).await? == true {
            let expression = "globalThis.__reloading = true; location.reload()";
            self.send("evaluate", json!({ "expression": expression })).await?;
            self.ask("reloaded", &json!([]), &[]).await?;
        } else {
            self.send("goto", json!({ "url": url })).await?;
        }

        Ok(())
    }

    /// Find an element, then act on it. Returns whether there was anything to do: a box that's
    /// already checked isn't clicked.
    async fn act(
        &self,
        find: &str,
        args: &Value,
        command: &str,
        payload: &Value,
        scopes: &[String],
    ) -> Result<bool, Problem> {
        let mut tried = false;

        loop {
            let element = self.ask(find, args, scopes).await?;
            let Some(element) = element.as_str() else {
                return Ok(false);
            };

            let mut request = match payload {
                Value::Null => json!({}),
                payload => payload.clone(),
            };
            request["selector"] = json!(element);
            let held = self
                .tab
                .emulated
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .modifiers;
            if command == "click" && held != 0 {
                request["modifiers"] = json!(held);
            }
            match self.send(command, request).await {
                Ok(_) => return Ok(true),
                // The page swapped the element for a new copy just after it was found, so nothing has
                // been done to it yet. Any other error may come after a click, which mustn't happen
                // twice.
                Err(error) if !tried && error.contains("Timed out after") => tried = true,
                Err(error) => return Err(error.into()),
            }
        }
    }

    /// Ask the page something. Asking changes nothing, so when the page goes away before it
    /// answers, the next page is asked instead.
    async fn ask(&self, action: &str, args: &Value, scopes: &[String]) -> Result<Value, Problem> {
        self.ask_with(action, args, scopes, "undefined").await
    }

    /// Ask, and give the page a JavaScript expression, as a function so that nothing needs eval.
    async fn ask_with(
        &self,
        action: &str,
        args: &Value,
        scopes: &[String],
        expression: &str,
    ) -> Result<Value, Problem> {
        let deadline = Instant::now() + self.tab.connection.lock().await.timeout;

        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            let question =
                json!({ "action": action, "args": args, "scopes": scopes, "timeout": left.as_millis() as u64 });

            match self
                .send(
                    "evaluate",
                    json!({ "expression": format!("({RUNTIME})({question}, () => ({expression}))") }),
                )
                .await
            {
                Err(error) if !left.is_zero() && NAVIGATED.iter().any(|sign| error.contains(sign)) => {
                    tokio::time::sleep(Duration::from_millis(5)).await;
                }
                Err(error) => return Err(error.into()),
                Ok(Value::Null) => return Err(self.dialog().await.into()),
                Ok(mut answer) if answer["ok"] == true => return Ok(answer["value"].take()),
                Ok(answer) => {
                    return Err(Problem {
                        message: answer["message"].as_str().unwrap_or_default().to_owned(),
                        seen: answer["seen"]
                            .as_array()
                            .map(|seen| seen.iter().filter_map(Value::as_str).map(str::to_owned).collect()),
                    });
                }
            }
        }
    }

    /// Describe the dialog that's stopping the page from answering.
    async fn dialog(&self) -> String {
        let dialog = self.send("dialog", Value::Null).await.unwrap_or_default();

        format!(
            "the page is showing the {} {:?}: answer it with accept_dialog, answer_dialog, or dismiss_dialog first",
            dialog["type"].as_str().unwrap_or("dialog"),
            dialog["message"].as_str().unwrap_or_default(),
        )
    }

    /// Wait until something can be clicked, and return the driver's handle for it.
    async fn element(&self, name: &str, scopes: &[String]) -> Result<Value, Problem> {
        self.ask("click", &json!([name]), scopes).await
    }

    async fn dialog_opened(&self, message: &str) -> Result<(), Problem> {
        let mut dialog = self.send("dialog", Value::Null).await?;

        if dialog.is_null() {
            let timeout = self.tab.connection.lock().await.timeout.as_millis() as u64;
            let question = json!({ "action": "dialog", "args": [], "scopes": [], "timeout": timeout });
            // The page stops answering once a dialog opens, so no answer means there's one.
            let answer = self
                .send("evaluate", json!({ "expression": format!("({RUNTIME})({question})") }))
                .await?;
            if !answer.is_null() {
                return Err(answer["message"].as_str().unwrap_or_default().to_owned().into());
            }
            dialog = self.send("dialog", Value::Null).await?;
        }

        match dialog["message"].as_str().unwrap_or_default() {
            actual if actual == message => Ok(()),
            actual => Err(format!("the dialog says {actual:?}").into()),
        }
    }

    async fn no_javascript_errors(&self) -> Result<(), Problem> {
        match self.console_errors().await.into_iter().next() {
            Some(error) => Err(error.into()),
            None => Ok(()),
        }
    }

    async fn no_console_logs(&self) -> Result<(), Problem> {
        match self.console().await.into_iter().next() {
            Some((_, message)) => Err(message.into()),
            None => Ok(()),
        }
    }

    async fn console_errors(&self) -> Vec<String> {
        self.console()
            .await
            .into_iter()
            .filter(|(level, _)| level == "SEVERE")
            .map(|(_, message)| message)
            .collect()
    }

    /// Everything the page has written to the console so far.
    async fn console(&self) -> Vec<(String, String)> {
        let logs = self.send("logs", Value::Null).await.unwrap_or_default();
        let mut console = self.tab.console.lock().unwrap_or_else(PoisonError::into_inner);

        for log in logs.as_array().into_iter().flatten() {
            let message = log["message"].as_str().unwrap_or_default();
            // Chrome always asks for an icon, which says nothing about the page.
            if !message.contains("/favicon.ico") {
                let level = log["level"].as_str().unwrap_or_default();
                console.push((level.to_owned(), message.to_owned()));
            }
        }

        console.clone()
    }

    /// Stop the test, with everything there is to know about why.
    async fn fail(&self, what: &str, problem: Problem, location: &Location<'_>) -> ! {
        let mut report = format!("browser: couldn't {what}: {}\n", problem.message);
        match problem.seen.as_deref() {
            Some([]) => report.push_str("\nThere are none on the page.\n"),
            Some(seen) => {
                let seen: Vec<_> = seen.iter().map(|name| format!("{name:?}")).collect();
                let _ = writeln!(report, "\nThe page has: {}", seen.join(", "));
            }
            None => {}
        }

        report.push('\n');
        if let Ok(Value::String(url)) = self.send("url", Value::Null).await
            && !url.is_empty()
        {
            let _ = writeln!(
                report,
                "Page:         {}",
                url.strip_prefix(self.tab.server.url()).unwrap_or(&url)
            );
        }
        for error in self.tab.server.errors() {
            let _ = writeln!(report, "Server error: {error}");
        }
        for error in self.console_errors().await {
            let _ = writeln!(report, "JavaScript:   {error}");
        }
        // Chrome can't take a picture behind a dialog: it would wait for someone to answer it. Nor can
        // it of a tab that a script opened another in front of, so it doesn't get long.
        let path = screenshot_path();
        if self.send("dialog", Value::Null).await == Ok(Value::Null)
            && self
                .tab
                .connection
                .lock()
                .await
                .send_within(Duration::from_secs(5), "screenshot", json!({ "path": path }))
                .await
                .is_ok()
        {
            let _ = writeln!(report, "Screenshot:   {}", path.display());
        }

        panic!("{report}\nat {location}");
    }
}

/// Where a failed test's picture goes: `BROWSER_SCREENSHOTS`, or the temporary directory, so
/// nothing has to be added to `.gitignore`.
fn screenshot_path() -> PathBuf {
    let directory = std::env::var_os("BROWSER_SCREENSHOTS")
        .filter(|directory| !directory.is_empty())
        .map_or_else(|| std::env::temp_dir().join("laravel-browser"), PathBuf::from);
    let directory = std::path::absolute(&directory).unwrap_or(directory);

    // The test harness names each test's thread after it.
    let thread = std::thread::current();
    let name: String = thread
        .name()
        .unwrap_or("test")
        .chars()
        .map(|character| {
            if character.is_alphanumeric() || character == '_' {
                character
            } else {
                '-'
            }
        })
        .collect();

    directory.join(format!("{name}.png"))
}
