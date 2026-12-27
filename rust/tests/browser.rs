mod app;

use std::panic::AssertUnwindSafe;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use futures_util::FutureExt;
use laravel::axum;
use laravel::model::create;
use laravel::testing::prelude::*;
use laravel_browser::{Device, Visit};

use crate::app::{Note, User, create as application, create_with_https};

#[laravel::test(app = application)]
async fn a_guest_signs_up(app: Application) -> laravel::Result<()> {
    app.visit("/register")
        .fill("Name", "Taylor Otwell")
        .fill("Email", "taylor@laravel.com")
        .fill("Password", "secret")
        .press("Sign up")
        .assert_path_is("/dashboard")
        .assert_title("Dashboard")
        .assert_see("Hello, Taylor Otwell")
        .press("Log out")
        .assert_path_is("/")
        .visit("/dashboard")
        .assert_path_is("/register")
        .await;

    // What the browser did is in the test's own database transaction.
    assert_eq!(
        User::query()
            .filter(User::email.eq("taylor@laravel.com"))
            .count()
            .await?,
        1
    );

    Ok(())
}

#[laravel::test(app = application)]
async fn a_form_comes_back_with_its_errors(app: Application) {
    app.visit("/register")
        .press("Sign up")
        .assert_path_is("/register")
        .assert_see_in("[role=alert]", "The name field is required.")
        .await;
}

#[laravel::test(app = application)]
async fn the_browser_acts_as_a_user(app: Application) -> laravel::Result<()> {
    let taylor = create!(User {
        name: "Taylor",
        email: "taylor@laravel.com",
        password: "secret"
    })
    .await?;

    let page = app
        .visit("/dashboard")
        .acting_as(&taylor)
        .assert_see("Hello, Taylor")
        .await;
    page.refresh().assert_see("Hello, Taylor").await;

    app.visit("/dashboard").assert_path_is("/register").await;

    Ok(())
}

#[laravel::test(app = application)]
async fn two_browsers_dont_share_a_session(app: Application) {
    let sign_up = async |name: &str| {
        app.visit("/register")
            .fill("Name", name)
            .fill("Email", format!("{name}@laravel.com"))
            .fill("Password", "secret")
            .press("Sign up")
            .await
    };
    let laptop = sign_up("Taylor").await;
    let phone = sign_up("Abigail").await;

    laptop.refresh().assert_see("Hello, Taylor").await;
    phone.refresh().assert_see("Hello, Abigail").await;
}

#[laravel::test(app = application)]
async fn a_page_drawn_by_javascript(app: Application) -> laravel::Result<()> {
    create!(Note { body: "From the test" }).await?;

    app.visit("/pages/app")
        .assert_see("From the test")
        .assert_count("li", 1)
        .fill("Note", "From the browser")
        .press("Add note")
        .assert_see_in("ul", "From the browser")
        .assert_count("li", 2)
        .click("About")
        .assert_path_is("/pages/app/about")
        .assert_see("About this app")
        .back()
        .assert_see("From the browser")
        .forward()
        .assert_see("About this app")
        .assert_no_javascript_errors()
        .await;

    assert_eq!(Note::query().count().await?, 2);

    Ok(())
}

#[laravel::test(app = application)]
async fn filling_fields(app: Application) {
    let page = app
        .visit("/pages/fields")
        .assert_value("Email address", "old@example.com")
        .fill("Email address", "new@example.com") // by a label with a "*" after it
        .assert_value("email", "new@example.com") // by id
        .fill("Password", "one") // not "Confirm password"
        .fill("Confirm password", "two")
        .assert_value("password", "one")
        .assert_value("password_confirmation", "two")
        .fill("Search posts…", "laravel") // by placeholder
        .assert_value("Search", "laravel") // by aria-label
        .fill("nickname", "tay") // by name
        .fill("[name=nickname]", "otwell") // by CSS selector
        .assert_value("nickname", "otwell")
        .fill("Bio", "Line one\nLine two")
        .assert_value("Bio", "Line one\nLine two")
        .fill("Born on", "1986-06-01")
        .assert_value("Born on", "1986-06-01")
        .fill("Alarm", "07:30")
        .assert_value("Alarm", "07:30")
        .fill("Volume", "8")
        .assert_value("Volume", "8")
        .fill("Age", "38")
        .assert_value("Age", "38")
        .fill("Notes", "Final")
        .assert_value("Notes", "Final")
        .fill("Email address", "")
        .assert_value("Email address", "")
        .keys("nickname", ["!", "{enter}"])
        .assert_value("nickname", "otwell!")
        .await;

    // The page's own listeners heard all of it, as a framework's would.
    for event in [
        "input user_email new@example.com",
        "input born 1986-06-01",
        "change volume 8",
        "input notes Final",
    ] {
        page.assert_see_in("#events", event).await;
    }
}

#[laravel::test(app = application)]
async fn checking_and_choosing(app: Application) {
    let page = app
        .visit("/pages/fields")
        .assert_not_checked("I agree to the terms")
        .check("I agree to the terms")
        .check("I agree to the terms") // already checked, so it stays checked
        .assert_checked("I agree to the terms")
        .check("Remember me") // a hidden input with a drawn box
        .assert_checked("Remember me")
        .assert_checked("Send me updates")
        .uncheck("Send me updates")
        .assert_not_checked("Send me updates")
        .check("Large")
        .assert_checked("Large")
        .check("Small")
        .assert_not_checked("Large")
        .check("Notifications") // a button that acts as a switch
        .assert_checked("Notifications")
        .select("Country", "Denmark")
        .assert_value("Country", "Denmark") // not "Country code"
        .assert_value("Country", "dk")
        .select("country", "uk")
        .assert_value("Country", "United Kingdom")
        .select("Skills", "Go")
        .select("Skills", "Rust")
        .select("Plan", "Pro") // a list made of divs, which opens late
        .assert_see_in("#plan", "Pro")
        .assert_see_in("#events", "change terms on=true")
        .attach("Avatar", "Cargo.toml") // a hidden input, as upload buttons have
        .assert_see_in("#events", "change avatar Cargo.toml")
        .attach_many("Photos", ["Cargo.toml", "Cargo.lock"])
        .assert_see_in("#events", "change photos Cargo.toml,Cargo.lock")
        .assert_enabled("Save")
        .assert_disabled("Publish")
        .await;

    let skills = page
        .script("[...document.querySelector('[name=skills]').selectedOptions].map((o) => o.text)")
        .await;
    assert_eq!(skills, json!(["Go", "Rust"]));
}

/// A fieldset turns off everything in it, so each step waits for it to be turned on.
#[laravel::test(app = application)]
async fn a_fieldset_thats_enabled_late(app: Application) {
    let page = app.visit("/pages/fields").await;

    for steps in [
        page.fill("Coupon", "LARACON").assert_value("Coupon", "LARACON"),
        page.keys("Coupon", ["LARACON"]).assert_value("Coupon", "LARACON"),
        page.select("Delivery", "Express").assert_value("Delivery", "Express"),
        page.check("Gift wrap").assert_checked("Gift wrap"),
        page.press("Apply").assert_see_in("#extras", "Applied"),
    ] {
        page.refresh().assert_disabled("Coupon").press("Add extras").await;
        steps.await;
    }
}

#[laravel::test(app = application)]
async fn pressing_and_clicking(app: Application) {
    let page = app.visit("/pages/clicks").await;

    for (what, steps, said) in [
        ("a button whose name a link shares", page.press("Log in"), "form login"),
        ("an exact name before a longer one", page.press("Save"), "saved"),
        ("part of a name", page.press("as draft"), "draft"),
        ("a submit input", page.press("Send it"), "sent"),
        ("a name shown in capitals", page.press("Sign up"), "shouted"),
        ("a name for screen readers", page.press("Close"), "closed"),
        ("an icon's title", page.press("Find"), "searched"),
        ("a test marker", page.press("@archive"), "archived"),
        (
            "something that isn't a button",
            page.click("A row you can click"),
            "row",
        ),
        ("a CSS selector", page.click("#post-2 button"), "deleted 2"),
        ("the first of several", page.press("Delete"), "deleted 1"),
        (
            "one part of the page",
            page.within("#post-2", |post| post.press("Delete")),
            "deleted 2",
        ),
        (
            "after that part",
            page.within("#post-2", |post| post.assert_see("Second post"))
                .press("Delete"),
            "deleted 1",
        ),
        ("one that's below the fold", page.press("Far below"), "far"),
        (
            "one that shows up late",
            page.press("Wait for it").press("Better late"),
            "late",
        ),
        (
            "one that's covered for a while",
            page.press("Uncover").press("Covered"),
            "covered",
        ),
        ("one that's moving", page.press("Slide").press("Catch me"), "caught"),
        ("a link to a frame", page.click("Preview"), "previewed"),
        (
            "one that keeps being replaced",
            page.press("Churn").press("Fresh"),
            "churned",
        ),
    ] {
        println!("{what}");
        page.script("say('')").await;
        steps.assert_see_in("#said", said).await;
    }

    page.assert_see("All posts") // in capitals on the page
        .assert_dont_see("Secret")
        .press("Dismiss")
        .assert_dont_see("Going away")
        .click("Log in")
        .assert_path_is("/pages/second?from=nav")
        .assert_path_is("/pages/*")
        .assert_visible("h1")
        .assert_missing("form")
        .await;

    assert_eq!(page.text("h1").await, "Second page");
    assert!(page.url().await.ends_with("/pages/second?from=nav"));
}

#[laravel::test(app = application)]
async fn a_new_tab_opens_in_this_one(app: Application) {
    app.visit("/pages/clicks")
        .click("Link in a new tab")
        .assert_path_is("/pages/second?from=link")
        .assert_see("Second page")
        .visit("/pages/clicks")
        .press("Form in a new tab")
        .assert_path_is("/pages/second?from=form")
        .assert_see("Second page")
        .visit("/pages/clicks")
        .press("Button in a new tab")
        .assert_path_is("/pages/second?from=button")
        .assert_see("Second page")
        .await;
}

#[laravel::test(app = application)]
async fn visiting_a_path_with_a_url_in_it(app: Application) {
    app.visit("/pages/second?next=https://laravel.com")
        .assert_path_is("/pages/second?next=https://laravel.com")
        .visit("pages/second?next=https://laravel.com/docs#top")
        .assert_path_is("/pages/second?next=https://laravel.com/docs")
        .assert_see("Second page")
        .await;
}

/// The application's own links start with `APP_URL`, which nothing answers while it's being tested.
#[laravel::test(app = create_with_https)]
async fn visiting_the_applications_own_links(app: Application) -> laravel::Result<()> {
    let show = route!(app::invitation, 7)?;
    let accept = laravel::url::signed_route(app::accept_invitation, 8)?;

    app.visit(&show)
        .assert_path_is("/invitations/7")
        .assert_path_is(&show)
        .visit(format!("{show}?tab=team#top"))
        .assert_path_is("/invitations/7?tab=team")
        .visit(&accept)
        .assert_path_is("/invitations/8")
        .assert_see("Invitation 8")
        .visit(format!("{accept}0"))
        .assert_see("This link isn't valid")
        .await;

    Ok(())
}

#[laravel::test(app = application)]
async fn visiting_a_section_loads_the_page(app: Application) {
    let page = app.visit("/pages/clicks#first").await;

    for (what, load) in [
        ("a section of this page", page.visit("/pages/clicks#second")),
        ("the same section", page.visit("/pages/clicks#second")),
        ("a refresh", page.refresh()),
    ] {
        page.press("Save").assert_see_in("#said", "saved").await;
        load.await;
        let said = page.script("document.querySelector('#said').textContent").await;
        assert_eq!(said, "", "{what} didn't load the page again");
        assert!(page.url().await.ends_with("/pages/clicks#second"), "{what}");
    }
}

/// Chrome can't take a picture of a tab that's behind another, and nobody should wait to hear that.
#[laravel::test(app = application)]
async fn a_failure_behind_another_window_is_reported_soon(app: Application) {
    let started = Instant::now();
    let steps = app
        .visit("/pages/clicks")
        .press("Open a window")
        .wait_up_to(100.milliseconds())
        .assert_see("Welcome back");
    let failure = failure_of(steps.into_future()).await;

    assert!(failure.contains("the page doesn't say \"Welcome back\""), "{failure}");
    assert!(
        started.elapsed() < Duration::from_secs(30),
        "the failure took {:?}",
        started.elapsed()
    );
}

#[laravel::test(app = application)]
async fn waiting_longer_for_a_slow_page(app: Application) {
    let started = Instant::now();
    app.visit("/pages/clicks")
        .press("Create report")
        .wait_up_to(1.minute())
        .assert_see_in("#said", "report ready")
        .await;
    assert!(
        started.elapsed() < Duration::from_secs(15),
        "a minute is the limit, not the wait"
    );

    let hurried = app
        .visit("/pages/clicks")
        .wait_up_to(100.milliseconds())
        .press("Create report");
    let failure = failure_of(hurried.assert_see_in("#said", "report ready").into_future()).await;
    assert!(
        failure.contains("doesn't say \"report ready\""),
        "a short wait didn't run out:\n{failure}"
    );
}

#[laravel::test(app = application)]
async fn waiting_longer_for_a_page_to_load(app: Application) -> laravel::Result<()> {
    let router = axum::Router::new()
        .route(
            "/",
            axum::routing::get(async || axum::response::Html(r#"<h1>Worth the wait</h1><img src="/image">"#)),
        )
        .route(
            "/image",
            axum::routing::get(async || tokio::time::sleep(Duration::from_secs(6)).await),
        );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let url = format!("http://{}", listener.local_addr()?);
    tokio::spawn(async move { axum::serve(listener, router).await });

    app.visit("/")
        .wait_up_to(1.minute())
        .visit(url)
        .assert_see("Worth the wait")
        .await;

    Ok(())
}

/// The server counts what it's sent, so a click that's made twice can't go unseen.
#[laravel::test(app = application)]
async fn a_click_that_times_out_isnt_made_again(app: Application) -> laravel::Result<()> {
    let saves = Arc::new(AtomicUsize::new(0));
    let count = Arc::clone(&saves);
    let form = r#"<form method="post" action="/"><button>Pay</button></form>"#;
    let router = axum::Router::new()
        .route(
            "/",
            axum::routing::get(async move || axum::response::Html(form)).post(async move || {
                count.fetch_add(1, Ordering::Relaxed);
                axum::response::Html(format!(r#"{form}<img src="/image">"#))
            }),
        )
        .route(
            "/image",
            axum::routing::get(async || tokio::time::sleep(Duration::from_secs(8)).await),
        );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let url = format!("http://{}", listener.local_addr()?);
    tokio::spawn(async move { axum::serve(listener, router).await });

    let failure = failure_of(app.visit(url).press("Pay").into_future()).await;

    assert!(failure.contains("timed out waiting for the page to load"), "{failure}");
    assert_eq!(saves.load(Ordering::Relaxed), 1, "the form was sent more than once");

    Ok(())
}

/// The driver hands the same few pages from test to test, and each has to run its scripts.
#[laravel::test(app = application)]
async fn a_page_thats_used_again_runs_its_javascript(app: Application) {
    for _ in 0..25 {
        let page = app.visit("/pages/fields").await;
        let missing = page.script("document.querySelector('#form').onsubmit === null").await;

        assert_eq!(missing, false, "the page loaded without its JavaScript");
    }
}

#[laravel::test(app = application)]
async fn dialogs(app: Application) {
    app.visit("/pages/clicks")
        .press("Warn")
        .accept_dialog()
        .press("Ask")
        .accept_dialog()
        .assert_see_in("#said", "yes")
        .press("Ask")
        .dismiss_dialog()
        .assert_see_in("#said", "no")
        .press("Greet")
        .answer_dialog("Taylor")
        .assert_see_in("#said", "hello Taylor")
        .await;
}

#[laravel::test(app = application)]
async fn devices_and_dark_mode(app: Application) {
    let page = app
        .visit("/pages/second")
        .assert_see("light")
        .in_dark_mode()
        .refresh()
        .assert_see("dark")
        .on_mobile()
        .await;
    assert_eq!(page.script("innerWidth").await, 390);

    let page = page.resize(800, 600).await;
    assert_eq!(page.script("innerWidth").await, 800);

    // The page is wiped before another test gets it.
    drop(page);
    app.visit("/pages/second").assert_see("light").await;
}

#[laravel::test(app = application)]
async fn a_screenshot_is_saved(app: Application) -> laravel::Result<()> {
    let directory = tempfile::tempdir()?;
    let path = directory.path().join("shots/home.png");

    app.visit("/").screenshot(&path).await;

    assert!(std::fs::read(path)?.starts_with(b"\x89PNG"));

    Ok(())
}

#[laravel::test(app = application)]
async fn steps_dont_wait_longer_than_they_need(app: Application) {
    let page = app.visit("/pages/clicks").await;

    let started = Instant::now();
    for _ in 0..50 {
        page.press("Save").assert_see_in("#said", "saved").await;
    }
    let each = started.elapsed() / 50;

    println!("a press and an assertion took {each:?}");
    assert!(
        each < Duration::from_millis(100),
        "a press and an assertion took {each:?}"
    );
}

/// The message that steps which should fail panic with.
async fn failure_of<T: std::fmt::Debug>(steps: impl Future<Output = T>) -> String {
    let panic = AssertUnwindSafe(steps)
        .catch_unwind()
        .await
        .expect_err("the steps passed, but they should have failed");

    *panic.downcast::<String>().expect("the panic has a message")
}

/// Every step fails when it should. A step that can't fail proves nothing.
#[laravel::test(app = application)]
async fn more_ways_to_use_a_page(app: Application) {
    app.visit("/pages/coverage")
        .double_click("Twice")
        .assert_see_in("#said", "twice")
        .right_click("Options")
        .assert_see_in("#said", "context")
        .drag("#card", "#done")
        .assert_see_in("#said", "dropped")
        .drag_by("#handle", 30, 10)
        .assert_see_in("#said", "moved 30 10")
        .clear("Name")
        .assert_value("Name", "")
        .scroll_to("Far away")
        .assert_script("window.scrollY > 0", true)
        .assert_dont_see("Hidden until hovered")
        .hover("Menu")
        .assert_see("Hidden until hovered")
        .await;
}

#[laravel::test(app = application)]
async fn more_assertions(app: Application) {
    let page = app
        .visit("/pages/coverage?sort=name#top")
        .assert_dont_see_in("h1, #said", "nothing like this")
        .assert_see_anything_in(".docs")
        .assert_see_nothing_in("#empty")
        .assert_see_link("Docs")
        .assert_dont_see_link("Pricing")
        .assert_path_is_not("/")
        .assert_path_begins_with("/pages")
        .assert_path_ends_with("coverage")
        .assert_path_contains("es/cov")
        .assert_url_is("/pages/coverage?sort=name#top")
        .assert_fragment_is("top")
        .assert_fragment_is_not("bottom")
        .assert_fragment_begins_with("to")
        .assert_title_contains("Coverage")
        .assert_query_string_present("sort")
        .assert_query_string_has("sort", "name")
        .assert_query_string_missing("page")
        .assert_attribute(".docs", "href", "/pages/second")
        .assert_attribute_contains(".docs", "rel", "help")
        .assert_attribute_doesnt_contain(".docs", "rel", "nofollow")
        .assert_attribute_missing(".docs", "target")
        .assert_aria_attribute(".docs", "label", "Read the docs")
        .assert_data_attribute(".docs", "kind", "guide")
        .assert_present("#hidden")
        .assert_not_present("#nowhere")
        .assert_not_focused("Name")
        .click("Name")
        .assert_focused("Name")
        .assert_selected("Colour", "Green")
        .assert_not_selected("Colour", "r")
        .assert_value_is_not("Name", "Abigail")
        .press("Rename soon")
        .assert_value_is_not("Name", "Taylor")
        .assert_script("(document.querySelector('#name').value = 'Taylor')", "Taylor")
        .assert_indeterminate("Some of them")
        .assert_source_has(r#"data-kind="guide""#)
        .assert_source_missing("data-nothing")
        .assert_script("document.title", "Coverage page")
        .assert_no_broken_images()
        .assert_no_smoke()
        .press("Warn soon")
        .assert_dialog_opened("Later")
        .accept_dialog()
        .await;

    assert_eq!(page.value("Name").await, "Taylor");
    assert_eq!(page.attribute(".docs", "data-kind").await, "guide");
    assert_eq!(page.title().await, "Coverage page");
    assert!(page.content().await.contains("Far away"));
}

#[laravel::test(app = application)]
async fn setting_up_the_browser(app: Application) {
    app.visit("/pages/settings")
        .locale("da-DK")
        .timezone("Asia/Tokyo")
        .on(Device::IPhone15)
        .geolocation(55.5, 12.5)
        .assert_see_in("#locale", "da-DK da-DK")
        .assert_see_in("#timezone", "Asia/Tokyo")
        .assert_see_in("#size", "393 touch true")
        .press("Where am I?")
        .assert_see_in("#place", "55.5, 12.5")
        .offline()
        .assert_see_in("#network", "offline")
        .online()
        .assert_see_in("#network", "online")
        .visit("/headers")
        .assert_see_in("#agent", "iPhone")
        .assert_see_in("#language", "da-DK")
        .await;
}

#[laravel::test(app = application)]
async fn cookies_and_held_keys(app: Application) {
    let page = app
        .visit("/pages/settings")
        .set_cookie("flavour", "oatmeal")
        .assert_has_cookie("flavour")
        .assert_cookie_missing("theme")
        .press("Remember")
        .assert_see("saved")
        .assert_has_cookie("theme")
        .hold_key("shift")
        .press("Choose")
        .assert_see_in("#said", "shift click")
        .release_key("shift")
        .press("Choose")
        .assert_script("document.querySelector('#said').textContent", "click")
        .await;

    assert_eq!(page.cookie("flavour").await, "oatmeal");
}

#[laravel::test(app = application)]
async fn steps_inside_a_frame(app: Application) {
    app.visit("/pages/settings")
        .within_frame("#inner", |frame| {
            frame
                .fill("Card number", "4242")
                .press("Pay")
                .assert_see("paid 4242")
                .assert_path_is("/pages/frame")
        })
        .assert_dont_see("paid 4242")
        .await;
}

#[laravel::test(app = application)]
async fn accessibility_and_screenshots(app: Application) {
    let directory = tempfile::tempdir().expect("a temporary directory");
    let picture = directory.path().join("home.png");

    app.visit("/pages/accessible")
        .screenshot(&picture)
        .assert_no_accessibility_issues()
        .assert_screenshot_matches(&picture)
        .await;
}

#[laravel::test(app = application)]
async fn a_changed_page_doesnt_match_its_screenshot(app: Application) {
    let directory = tempfile::tempdir().expect("a temporary directory");
    let picture = directory.path().join("home.png");

    let failure = failure_of(
        app.visit("/pages/accessible")
            .wait_up_to(1.second())
            .screenshot(&picture)
            .press("Spoil it")
            .assert_screenshot_matches(&picture)
            .into_future(),
    )
    .await;

    assert!(failure.contains("pixels are different"), "{failure}");
}

#[laravel::test(app = application)]
async fn steps_in_a_popup(app: Application) {
    app.visit("/pages/settings")
        .press("Pay in a window")
        .within_popup(|popup| {
            popup
                .fill("Card number", "4242")
                .press("Pay")
                .assert_see("paid 4242")
                .assert_path_is("/pages/frame")
        })
        .assert_path_is("/pages/settings")
        .press("Choose")
        .assert_see("click")
        .await;
}

macro_rules! failures {
    ($($name:ident: $path:literal $(. $step:ident($($argument:expr),*))+ => [$($want:literal),+],)*) => {
        mod failures {
            use super::*;

            $(
                #[laravel::test(app = application)]
                async fn $name(app: Application) {
                    let failure = failure_of(app.visit($path)$(.$step($($argument),*))+.into_future()).await;

                    for want in [$($want),+, &format!("at {}:", file!())] {
                        assert!(failure.contains(want), "the failure doesn't say {want:?}:\n{failure}");
                    }
                }
            )*
        }
    };
}

failures! {
    press: "/register".press("Register") => ["couldn't press \"Register\": there's no button \"Register\"", "The page has: \"Sign up\"", "/register", "Screenshot:"],
    press_a_link: "/pages/second".press("Back to clicks") => ["there's no button", "There are none on the page."],
    press_disabled: "/pages/fields".press("Publish") => ["can't be clicked: it's disabled"],
    press_covered: "/pages/clicks".press("Covered") => ["can't be clicked: <div id=\"overlay\"> is covering it"],
    press_hidden: "/pages/clicks".press("Secret") => ["there's no button \"Secret\""],
    click: "/pages/second".click("Nowhere") => ["there's no link or button \"Nowhere\"", "\"Back to clicks\""],
    fill: "/register".fill("Phone", "1") => ["there's no field \"Phone\"", "The page has: \"Name\", \"Email\", \"Password\""],
    fill_disabled: "/pages/fields".fill("Locked", "1") => ["can't be filled: it's disabled"],
    fill_read_only: "/pages/fields".fill("Read only", "1") => ["can't be filled: it's read-only"],
    fill_in_a_fieldset: "/pages/fields".fill("Coupon", "1") => ["the field \"Coupon\" can't be filled: it's disabled"],
    fill_a_checkbox: "/pages/fields".fill("I agree to the terms", "1") => ["which is checked rather than filled"],
    fill_a_file: "/pages/fields".fill("Avatar", "x") => ["use attach instead"],
    fill_a_list: "/pages/fields".fill("Country", "Denmark") => ["choose an option with select instead"],
    fill_a_bad_date: "/pages/fields".fill("Born on", "June") => ["\"June\" isn't a date"],
    check: "/pages/fields".check("Nothing") => ["there's no checkbox, radio or switch \"Nothing\"", "\"I agree to the terms\""],
    press_in_a_fieldset: "/pages/fields".press("Apply") => ["the button \"Apply\" can't be clicked: it's disabled"],
    check_in_a_fieldset: "/pages/fields".check("Gift wrap") => ["\"Gift wrap\" can't be clicked: it's disabled"],
    uncheck: "/pages/fields".uncheck("Nothing") => ["there's no checkbox, radio or switch \"Nothing\""],
    uncheck_a_radio: "/pages/fields".check("Large").uncheck("Large") => ["\"Large\" is a radio button, so check another one instead"],
    keys: "/pages/fields".keys("Nothing", ["1"]) => ["there's no element \"Nothing\"", "\"Email address\""],
    keys_disabled: "/pages/fields".keys("Locked", ["1"]) => ["\"Locked\" can't be typed into: it's disabled"],
    select_in_a_fieldset: "/pages/fields".select("Delivery", "Express") => ["the list \"Delivery\" can't be changed: it's disabled"],
    select_disabled: "/pages/fields".select("Country", "Atlantis") => ["the option \"Atlantis\" can't be chosen: it's disabled"],
    select_nothing: "/pages/fields".select("City", "Aarhus") => ["there's no list \"City\"", "The page has: \"Country\", \"Skills\""],
    select: "/pages/fields".select("Country", "Narnia") => ["has no option \"Narnia\"", "\"Denmark\""],
    select_in_divs: "/pages/fields".select("Plan", "Gold") => ["there's no option \"Gold\"", "\"Pro Max\""],
    attach: "/pages/fields".attach("Avatar", "missing.png") => ["there's no file at", "missing.png"],
    attach_disabled: "/pages/fields".attach("Contract", "Cargo.toml") => ["the file field \"Contract\" can't be used: it's disabled"],
    attach_a_folder: "/pages/fields".attach("Avatar", "src") => ["there's no file at"],
    attach_many: "/pages/fields".attach_many("Photos", ["Cargo.toml", "missing.png"]) => ["couldn't attach files to \"Photos\"", "missing.png"],
    within: "/pages/clicks".within("#post-9", |post| post) => ["\"#post-9\" isn't on the page"],
    a_bad_within: "/".within("h1[", |page| page) => ["\"h1[\" isn't a CSS selector"],
    see: "/".assert_see("Goodbye") => ["the page doesn't say \"Goodbye\"", "It says: Welcome"],
    see_hidden: "/pages/clicks".assert_see("Secret") => ["the page doesn't say \"Secret\""],
    see_elsewhere: "/pages/clicks".within("#post-1", |post| post.assert_see("Second post")) => ["It says: First post Delete"],
    dont_see: "/".assert_dont_see("Welcome") => ["the page says \"Welcome\""],
    see_in: "/".assert_see_in("h1", "Bye") => ["\"h1\" doesn't say \"Bye\""],
    a_bad_see_in: "/".assert_see_in("h1[", "Welcome") => ["\"h1[\" isn't a CSS selector"],
    path: "/".assert_path_is("/home") => ["the page is \"/\", not \"/home\""],
    title: "/".assert_title("Away") => ["the title is \"Home\", not \"Away\""],
    visible: "/".assert_visible("h2") => ["\"h2\" isn't on the page"],
    missing: "/".assert_missing("h1") => ["\"h1\" is on the page"],
    a_bad_selector: "/".assert_missing("h1[") => ["\"h1[\" isn't a CSS selector"],
    count: "/pages/clicks".assert_count(".card", 3usize) => ["there are 2 of \".card\" on the page, not 3"],
    value: "/pages/fields".assert_value("Locked", "yes") => ["has \"no\", not \"yes\""],
    checked: "/pages/fields".assert_checked("I agree to the terms") => ["is not checked"],
    not_checked: "/pages/fields".assert_not_checked("Send me updates") => ["is checked"],
    enabled: "/pages/fields".assert_enabled("Publish") => ["\"Publish\" is disabled"],
    enabled_nothing: "/register".assert_enabled("Register") => ["there's no field or button \"Register\"", "\"Name\", \"Email\", \"Password\", \"Sign up\""],
    disabled: "/pages/fields".assert_disabled("Save") => ["\"Save\" is enabled"],
    more_assert_attribute_contains: "/pages/coverage".wait_up_to(1.second()).assert_attribute_contains(".docs", "rel", "zzz") => ["is \"help noopener\""],
    accessibility: "/pages/accessible".press("Spoil it").assert_no_accessibility_issues() => ["pass the accessibility checks", "label"],
    cookie: "/pages/coverage".assert_has_cookie("nope") => ["there's no cookie \"nope\""],
    cookie_missing: "/pages/coverage".set_cookie("flavour", "oat").assert_cookie_missing("flavour") => ["there's a cookie \"flavour\""],
    hold_key: "/pages/coverage".hold_key("super") => ["there's no key to hold called \"super\""],
    frame: "/pages/coverage".wait_up_to(1.second()).within_frame("#nope", |frame| frame) => ["there's no frame \"#nope\""],
    time_zone: "/pages/coverage".timezone("Nowhere/Here") => ["use the time zone \"Nowhere/Here\""],
    popup: "/pages/coverage".wait_up_to(1.second()).within_popup(|popup| popup) => ["couldn't look within the popup", "didn't open a window or tab"],
    a_server_error: "/broken".assert_see("Printed") => ["Server error: GET /broken: the printer is on fire"],
    javascript: "/pages/clicks".press("Break").assert_no_javascript_errors() => ["nothing is not defined"],
    an_open_dialog: "/pages/clicks".press("Ask").assert_see("All") => ["the page is showing the confirm \"Sure?\"", "accept_dialog"],
}

/// These give a value rather than a page, so they're checked apart from the steps.
#[laravel::test(app = application)]
async fn reading_the_page_fails_like_a_step(app: Application) {
    let page = app.visit("/").wait_up_to(100.milliseconds()).await;

    for (selector, want) in [
        ("h2", "\"h2\" isn't on the page"),
        ("h1[", "\"h1[\" isn't a CSS selector"),
    ] {
        let failure = failure_of(page.text(selector)).await;
        assert!(failure.contains(want), "{failure}");
    }

    let failure = failure_of(page.script("nope()")).await;
    assert!(failure.contains("nope is not defined"), "{failure}");
}

#[laravel::test(app = application)]
async fn a_failure_names_the_line_of_its_step(app: Application) {
    let line = line!() + 4;
    #[rustfmt::skip]
    let steps = app
        .visit("/pages/clicks")
        .press("Nothing")
        .press("Save");

    let failure = failure_of(steps.into_future()).await;

    assert!(failure.contains(&format!("browser.rs:{line}:")), "{failure}");
}
