//! Puts the test's own application on a port, so the browser and the test share one database
//! transaction, clock, and set of fakes.

use std::collections::HashSet;
use std::net::SocketAddr;
use std::sync::{Arc, Mutex, PoisonError};

use laravel::Application;
use laravel::axum::Router;
use laravel::axum::extract::{OriginalUri, Request};
use laravel::axum::http::{Extensions, HeaderValue, Uri, header};
use laravel::axum::response::{IntoResponse, Response};
use laravel_http::errors::Handled;
use tokio::net::TcpListener;
use tokio::task::JoinHandle;
use tower::ServiceExt;

/// Adds something to every request the browser makes, such as the user it acts as.
pub(crate) type Extend = Arc<dyn Fn(&mut Extensions) + Send + Sync>;

struct Shared {
    url: String,
    /// Where the application's own links start: `APP_URL`.
    root: String,
    /// The signatures of the links that were made for `root`.
    signed: Mutex<HashSet<String>>,
    extend: Mutex<Vec<Extend>>,
    errors: Mutex<Vec<String>>,
}

impl Shared {
    /// What follows `root` in one of the application's own links, such as `route!` gives. Anything
    /// else comes back as it is.
    fn path(&self, link: &str) -> String {
        match link.strip_prefix(&self.root) {
            Some(rest) if rest.is_empty() || rest.starts_with(['/', '?', '#']) => {
                format!("/{}", rest.strip_prefix('/').unwrap_or(rest))
            }
            _ => link.to_owned(),
        }
    }

    /// Where the browser finds `path`. Nothing answers at `root` while the application is being
    /// tested, so its own links open here.
    fn address(&self, path: &str) -> String {
        let local = self.path(path);
        if is_url(&local) {
            return local;
        }
        if local != path
            && let Some(signature) = signature_of(&local)
        {
            self.signed
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .insert(signature.to_owned());
        }

        format!("{}/{}", self.url, local.trim_start_matches('/'))
    }

    /// Have a link that was signed for `root` arrive there, as the signature covers the host too.
    fn arrive(&self, request: &mut Request) {
        let query = request.uri().to_string();
        let signed = signature_of(&query).is_some_and(|signature| {
            self.signed
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .contains(signature)
        });
        let path = request.uri().path_and_query().map_or("/", |path| path.as_str());

        if signed
            && let Ok(uri) = format!("{}{path}", self.root).parse::<Uri>()
            && let Some(host) = uri.authority()
            && let Ok(host) = HeaderValue::from_str(host.as_str())
        {
            request.headers_mut().insert(header::HOST, host);
            // The router in `start` has noted where the request really arrived, which comes first.
            request.extensions_mut().insert(OriginalUri(uri.clone()));
            *request.uri_mut() = uri;
        }
    }
}

/// Whether `path` is a full URL, rather than a path with one in its query string, such as
/// `/login?next=https://laravel.com`.
fn is_url(path: &str) -> bool {
    path.split_once("://")
        .is_some_and(|(scheme, _)| !scheme.contains(['/', '?', '#']))
}

fn signature_of(link: &str) -> Option<&str> {
    let (_, query) = link.split_once('?')?;

    query
        .split('#')
        .next()?
        .split('&')
        .find_map(|pair| pair.strip_prefix("signature="))
}

pub(crate) struct Server {
    shared: Arc<Shared>,
    task: JoinHandle<()>,
}

impl Server {
    pub(crate) async fn start(app: Application) -> Result<Self, String> {
        app.boot()
            .await
            .map_err(|error| format!("the application failed to boot: {error:#}"))?;

        let failed = |error: std::io::Error| format!("the application couldn't be served: {error}");
        let listener = TcpListener::bind("127.0.0.1:0").await.map_err(failed)?;
        let url = format!("http://{}", listener.local_addr().map_err(failed)?);

        let shared = Arc::new(Shared {
            url,
            root: app.scope(async || laravel::url::to("/")).await,
            signed: Mutex::default(),
            extend: Mutex::default(),
            errors: Mutex::default(),
        });
        let router = app.into_router();
        let handler = {
            let shared = Arc::clone(&shared);
            move |request: Request| handle(router.clone(), Arc::clone(&shared), request)
        };
        let service = Router::new()
            .fallback(handler)
            .into_make_service_with_connect_info::<SocketAddr>();
        let task = tokio::spawn(async move {
            let _ = laravel::axum::serve(listener, service).await;
        });

        Ok(Self { shared, task })
    }

    pub(crate) fn url(&self) -> &str {
        &self.shared.url
    }

    /// See [`Shared::path`].
    pub(crate) fn path(&self, link: &str) -> String {
        self.shared.path(link)
    }

    /// See [`Shared::address`].
    pub(crate) fn address(&self, path: &str) -> String {
        self.shared.address(path)
    }

    pub(crate) fn extend(&self, extend: Extend) {
        self.shared
            .extend
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(extend);
    }

    /// What went wrong on the server, to show beside a step that fails because of it.
    pub(crate) fn errors(&self) -> Vec<String> {
        self.shared
            .errors
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.task.abort();
    }
}

async fn handle(router: Router, shared: Arc<Shared>, mut request: Request) -> Response {
    for extend in &*shared.extend.lock().unwrap_or_else(PoisonError::into_inner) {
        extend(request.extensions_mut());
    }
    let line = format!("{} {}", request.method(), request.uri().path());
    shared.arrive(&mut request);

    // A browser drops requests when it leaves a page. Dropping their work half way would break the
    // database transaction that the rest of the test is using, so it runs to the end on its own.
    let mut response = match tokio::spawn(router.oneshot(request)).await {
        Ok(response) => response.into_response(),
        Err(error) => {
            return (
                laravel::axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                error.to_string(),
            )
                .into_response();
        }
    };

    if let Some(location) = response
        .headers()
        .get(header::LOCATION)
        .and_then(|location| location.to_str().ok())
        && shared.path(location) != location
        && let Ok(location) = HeaderValue::from_str(&shared.address(location))
    {
        response.headers_mut().insert(header::LOCATION, location);
    }

    if response.status().is_server_error() {
        let reason = match response.extensions().get::<Handled>() {
            Some(handled) => format!("{:#}", handled.error),
            None => response.status().to_string(),
        };
        shared
            .errors
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(format!("{line}: {reason}"));
    }

    response
}
