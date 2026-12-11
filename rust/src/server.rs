//! Puts the test's own application on a port, so the browser and the test share one database
//! transaction, clock, and set of fakes.

use std::net::SocketAddr;
use std::sync::{Arc, Mutex, PoisonError};

use laravel::Application;
use laravel::axum::Router;
use laravel::axum::extract::Request;
use laravel::axum::http::Extensions;
use laravel::axum::response::{IntoResponse, Response};
use laravel_http::errors::Handled;
use tokio::net::TcpListener;
use tokio::task::JoinHandle;
use tower::ServiceExt;

/// Adds something to every request the browser makes, such as the user it acts as.
pub(crate) type Extend = Arc<dyn Fn(&mut Extensions) + Send + Sync>;

#[derive(Default)]
struct Shared {
    extend: Mutex<Vec<Extend>>,
    errors: Mutex<Vec<String>>,
}

pub(crate) struct Server {
    pub(crate) url: String,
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

        let shared = Arc::new(Shared::default());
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

        Ok(Self { url, shared, task })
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

    // A browser drops requests when it leaves a page. Dropping their work half way would break the
    // database transaction that the rest of the test is using, so it runs to the end on its own.
    let response = match tokio::spawn(router.oneshot(request)).await {
        Ok(response) => response.into_response(),
        Err(error) => {
            return (
                laravel::axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                error.to_string(),
            )
                .into_response();
        }
    };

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
