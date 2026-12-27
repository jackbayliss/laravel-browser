//! The application the tests open: a real Laravel app with sessions, users, and a database.

use laravel::auth::{Auth, Authenticatable, RememberToken};
use laravel::axum::Form;
use laravel::axum::response::Html;
use laravel::config::Env;
use laravel::hash::PasswordHash;
use laravel::model::{self, create, model};
use laravel::prelude::*;

#[model]
#[derive(Authenticatable)]
pub struct User {
    pub id: u64,
    pub name: String,
    pub email: String,
    #[serde(skip)]
    pub password: PasswordHash,
    #[serde(skip)]
    pub remember_token: Option<RememberToken>,
}

#[model]
pub struct Note {
    pub id: u64,
    pub body: String,
}

laravel::db::migrations!(fn migrations = "tests/migrations");

fn page(title: &str, body: &str) -> Html<String> {
    Html(format!(
        r#"<!DOCTYPE html><html lang="en"><head><title>{title}</title></head><body>{body}</body></html>"#
    ))
}

async fn register_form(session: Session) -> Html<String> {
    let error: String = session.get("error").unwrap_or_default();

    page(
        "Register",
        &format!(
            r#"<p role="alert">{error}</p><form method="post" action="/register">
            <label>Name <input name="name"></label><label>Email <input name="email"></label>
            <label>Password <input name="password" type="password"></label><button>Sign up</button></form>"#
        ),
    )
}

#[laravel::input]
struct Register {
    name: String,
    email: String,
    password: String,
}

async fn register(auth: Auth<User>, session: Session, Form(form): Form<Register>) -> laravel::Result<Redirect> {
    if form.name.is_empty() {
        session.flash("error", "The name field is required.");
        return Ok(Redirect::to("/register"));
    }

    let user = create!(User {
        name: form.name,
        email: form.email,
        password: form.password
    })
    .await?;
    auth.login(&user).await?;

    Ok(Redirect::to("/dashboard"))
}

async fn dashboard(auth: Auth<User>) -> laravel::Result<Response> {
    let Some(user) = auth.user().await? else {
        return Ok(Redirect::to("/register").into_response());
    };
    let body = format!(
        r#"<h1>Hello, {}</h1><form method="post" action="/logout"><button>Log out</button></form>"#,
        user.name
    );

    Ok(page("Dashboard", &body).into_response())
}

async fn logout(auth: Auth<User>) -> laravel::Result<Redirect> {
    auth.logout().await?;

    Ok(Redirect::to("/"))
}

pub async fn invitation(Params(invitation): Params<u64>) -> Html<String> {
    page("Invitation", &format!("<h1>Invitation {invitation}</h1>"))
}

pub async fn accept_invitation(Params(invitation): Params<u64>, request: Request) -> laravel::Result<Response> {
    if !request.has_valid_signature() {
        return Ok(page("Invitation", "<h1>This link isn't valid</h1>").into_response());
    }

    Ok(Redirect::to(&route!(self::invitation, invitation)?).into_response())
}

async fn broken() -> laravel::Result<()> {
    Err(std::io::Error::other("the printer is on fire").into())
}

fn web(route: &mut Router) {
    route.get("/", async || page("Home", "<h1>Welcome</h1>"));
    route.get("/pages/fields", async || {
        Html(include_str!("../../../fixtures/fields.html"))
    });
    route.get("/pages/coverage", async || {
        Html(include_str!("../../../fixtures/coverage.html"))
    });
    route.get("/pages/clicks", async || {
        Html(include_str!("../../../fixtures/clicks.html"))
    });
    route.get("/pages/second", async || {
        Html(include_str!("../../../fixtures/second.html"))
    });
    route.get("/pages/app", async || Html(include_str!("../../../fixtures/app.html")));
    route.get("/pages/app/about", async || {
        Html(include_str!("../../../fixtures/app.html"))
    });

    route.get("/pages/settings", async || {
        Html(include_str!("../../../fixtures/settings.html"))
    });
    route.get("/pages/frame", async || {
        Html(include_str!("../../../fixtures/frame.html"))
    });
    route.get("/pages/accessible", async || {
        Html(include_str!("../../../fixtures/accessible.html"))
    });
    route.get("/headers", async |request: laravel::http::Request| {
        let header = |name| request.header(name).unwrap_or_default().to_owned();
        let body = format!(
            "<p id=\"agent\">{}</p><p id=\"language\">{}</p>",
            header("user-agent"),
            header("accept-language")
        );
        page("Headers", &body)
    });
    route.get("/register", register_form);
    route.post("/register", register);
    route.get("/dashboard", dashboard);
    route.post("/logout", logout);
    route.get("/invitations/{invitation}", invitation);
    route.get("/invitations/{invitation}/accept", accept_invitation);
    route.get("/broken", broken);
}

#[laravel::input]
struct NewNote {
    note: String,
}

async fn add_note(Json(input): Json<NewNote>) -> laravel::Result<laravel::http::NoContent> {
    create!(Note { body: input.note }).await?;

    Ok(laravel::http::NoContent)
}

fn api(route: &mut Router) {
    route.get("/notes", async || -> laravel::Result<_> {
        let notes = Note::query().order_by("id").get().await?;

        Ok(Json(notes.into_iter().map(|note| note.body).collect::<Vec<_>>()))
    });
    route.post("/notes", add_note);
}

pub fn create() -> Application {
    create_at("http://localhost")
}

pub fn create_with_https() -> Application {
    create_at("https://app.test")
}

fn create_at(url: &str) -> Application {
    let database = std::env::temp_dir().join("laravel-browser-tests");
    std::fs::create_dir_all(&database).expect("the database needs a directory");

    Application::configure()
        .replace_env(Env::from_iter([
            ("APP_ENV", "testing".to_owned()),
            ("APP_DEBUG", "true".to_owned()),
            ("APP_URL", url.to_owned()),
            (
                "APP_KEY",
                "base64:AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=".to_owned(),
            ),
            ("BCRYPT_ROUNDS", "4".to_owned()),
            ("CACHE_STORE", "memory".to_owned()),
            ("SESSION_DRIVER", "memory".to_owned()),
            (
                "DATABASE_URL",
                format!("sqlite://{}", database.join("test.sqlite").display()),
            ),
        ]))
        .with_migrations(migrations())
        .with_auth(|auth, _| {
            auth.session::<model::Users<User>>();
        })
        .with_routing(|routing, _| {
            routing.web(web).api(api);
        })
        .refresh_database()
        .create()
}
