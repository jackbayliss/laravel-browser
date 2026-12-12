use std::fmt::{self, Write as _};
use std::future::{Future, IntoFuture};
use std::panic::Location;
use std::path::PathBuf;
use std::pin::Pin;
use std::sync::{Arc, Mutex as SyncMutex, PoisonError};
use std::time::{Duration, Instant};

use laravel::Application;
use laravel::auth::Authenticatable;
use laravel::time::ExactDuration;
use laravel_http::auth::RequestUser;
use serde_json::{Value, json};
use tokio::sync::Mutex;

use crate::driver::{self, Connection};
use crate::server::{Extend, Server};

/// How long each step waits for what it needs, until `wait_up_to` changes it.
const TIMEOUT: Duration = Duration::from_secs(5);

/// The script that finds things and checks them, the same one the Go package uses.
const RUNTIME: &str = include_str!("page.js");

/// Errors that mean the page went away, rather than that something failed.
const NAVIGATED: [&str; 4] = [
    "Execution context was destroyed",
    "Cannot find default execution context",
    "Inspected target navigated or closed",
    "driver runtime missing",
];

/// Opens an application in a browser.
pub trait Visit {
    /// Open `path` in a browser of its own, with no cookies in it.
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
    console: SyncMutex<Vec<String>>,
}

impl fmt::Debug for Page {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Page")
            .field("application", &self.tab.server.url)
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
    NoJavaScriptErrors,
    WaitUpTo(Duration),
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
    /// page.press("Create report").wait_up_to(1.minutes()).assert_see("Your report is ready").await;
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
        { let path: &String = &path; format!("be at {path:?}") } => Action::Ask("pathIs", json!([path]))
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
}

/// Whether `path` is a full URL, rather than a path with one in its query string, such as
/// `/login?next=https://laravel.com`.
fn is_url(path: &str) -> bool {
    path.split_once("://")
        .is_some_and(|(scheme, _)| !scheme.contains(['/', '?', '#']))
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
            if let Err(problem) = page.take(step).await {
                page.fail(&step.what, problem, step.location).await;
            }
        }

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
            }),
        })
    }

    fn steps(&self) -> Steps {
        Steps {
            on: On::Page(self.clone()),
            extend: Vec::new(),
            steps: Vec::new(),
            scopes: Vec::new(),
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

    async fn send(&self, command: &str, payload: Value) -> Result<Value, String> {
        self.tab.connection.lock().await.send(command, payload).await
    }

    async fn take(&self, step: &Step) -> Result<(), Problem> {
        // Someone watching with HEADED=1 gets time to follow.
        if driver::headed() && !matches!(step.action, Action::Ask(..) | Action::NoJavaScriptErrors) {
            tokio::time::sleep(Duration::from_millis(300)).await;
        }

        match &step.action {
            Action::Visit(path) => {
                let url = if is_url(path) {
                    path.clone()
                } else {
                    format!("{}/{}", self.tab.server.url, path.trim_start_matches('/'))
                };
                self.open_url(&url).await?;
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
            Action::WaitUpTo(timeout) => self.tab.connection.lock().await.timeout = *timeout,
            Action::NoJavaScriptErrors => {
                if let Some(error) = self.console_errors().await.into_iter().next() {
                    return Err(error.into());
                }
            }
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

            let mut request = payload.clone();
            request["selector"] = json!(element);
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
        let deadline = Instant::now() + self.tab.connection.lock().await.timeout;

        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            let question =
                json!({ "action": action, "args": args, "scopes": scopes, "timeout": left.as_millis() as u64 });

            match self
                .send("evaluate", json!({ "expression": format!("({RUNTIME})({question})") }))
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
            "the page is showing the {} {:?}: answer it with accept_dialog or dismiss_dialog first",
            dialog["type"].as_str().unwrap_or("dialog"),
            dialog["message"].as_str().unwrap_or_default(),
        )
    }

    async fn console_errors(&self) -> Vec<String> {
        let logs = self.send("logs", Value::Null).await.unwrap_or_default();
        let mut console = self.tab.console.lock().unwrap_or_else(PoisonError::into_inner);

        for log in logs.as_array().into_iter().flatten() {
            let message = log["message"].as_str().unwrap_or_default();
            // Chrome always asks for an icon, which says nothing about the page.
            if log["level"] == "SEVERE" && !message.contains("/favicon.ico") {
                console.push(message.to_owned());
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
                url.strip_prefix(&self.tab.server.url).unwrap_or(&url)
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
