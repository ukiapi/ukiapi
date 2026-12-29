pub mod auth;
pub mod background_tasks;
pub mod body;
pub mod connection;
pub mod crypto;
pub mod dependencies;
pub mod docs;
pub mod extract;
pub mod extractors;
pub mod features;
pub mod handler;
pub mod health;
pub mod http;
pub mod lifecycle;
pub mod middleware;
pub mod mount;
pub mod projection;
pub mod response;
pub mod responses;
pub mod routing;
pub mod server;
pub mod static_files;
pub mod test_client;
#[cfg(feature = "tls")]
pub mod tls;
pub mod tower;
pub mod upload;
pub mod utils;
pub mod ws;

pub use axum;
pub use inventory;
pub use schemars::JsonSchema;
pub use serde::{Deserialize, Serialize};
pub use serde_json::{json, Value};
pub use ts_rs;
pub use ukiapi_macros::{delete, get, main, model, patch, post, put, websocket};
pub use validator::Validate;
pub use ws::{Message, WebSocket, WebSocketUpgrade};

pub use auth::{decode_jwt, encode_jwt, HTTPBearer, JWTAuth, OAuth2PasswordBearer};
pub use background_tasks::BackgroundTasks;
pub use connection::HTTPConnection;
pub use crypto::{
    decode_jwt_legacy_hs256, AuthError, HmacKey, JwtAlgorithm, JwtKeyring, TokenSigner,
    TokenVerifier,
};
pub use dependencies::{security, Dependency, Depends, Security};
pub use env_logger;
pub use extract::{Path, Request, State};
pub use extractors::{Query, ValidatedJson};
pub use features::scoped_di::{ScopedDependency, ScopedDepends, ScopedDiError};
pub use log::{error, info};
pub use projection::Projected;
pub use response::{HTTPException, Json, Response};
pub use responses::{
    FileResponse, HTMLResponse, PlainTextResponse, RedirectResponse, StreamingResponse,
};
pub use routing::{APIRouter, Routable, Route, Router, RouterBuilder, UkiApi};
pub use test_client::TestClient;
#[cfg(feature = "tls")]
pub use tls::TlsConfig;
pub use upload::UploadFile;
pub use utils::jsonable_encoder;

/// Start the server. Reads `UKIAPI_HOST` and `UKIAPI_PORT` from the
/// environment (set automatically by `uki run` / `uki dev`),
/// falling back to `127.0.0.1:3000`.
///
/// ```rust,no_run
/// #[tokio::main]
/// async fn main() {
///     // let app = ukiapi::routes![AppState, ...].build_router(state);
///     // ukiapi::serve(app).await;
/// }
/// ```
pub async fn serve(router: Router<()>) {
    env_logger::init();
    info!("Initializing UkiApi server...");

    let host = std::env::var("UKIAPI_HOST").unwrap_or_else(|_| "127.0.0.1".into());
    let port = std::env::var("UKIAPI_PORT").unwrap_or_else(|_| "3000".into());
    let addr = format!("{}:{}", host, port);

    let listener = tokio::net::TcpListener::bind(&addr)
        .await
        .unwrap_or_else(|e| {
            error!("Could not bind to {}: {}", addr, e);
            std::process::exit(1);
        });

    info!("🚀  Listening on  http://{}", addr);
    info!("📄  Swagger UI    http://{}/docs", addr);
    info!("📘  ReDoc         http://{}/redoc", addr);
    info!("🔧  OpenAPI JSON  http://{}/openapi.json", addr);

    crate::server::serve(
        listener,
        router.into_make_service_with_connect_info::<std::net::SocketAddr>(),
    )
    .with_graceful_shutdown(async move {
        tokio::signal::ctrl_c()
            .await
            .expect("failed to install CTRL+C handler");
        info!("Received shutdown signal.");
    })
    .await
    .unwrap();
}

/// A macro to initialize a `UkiApi` instance with a set of routes.
///
/// Usage: `routes![AppState, route1(), route2()]`
#[macro_export]
macro_rules! routes {
    ($state:ty, $($x:expr),* $(,)?) => {
        {
            let mut api = $crate::UkiApi::<$state>::new();
            $(
                api = api.route($x);
            )*
            api
        }
    };
}

/// Helper to generate a JSON schema for a type.
pub fn schema_for<T: schemars::JsonSchema>() -> serde_json::Value {
    serde_json::to_value(schemars::schema_for!(T)).unwrap()
}

/// Serve over HTTPS with post-quantum hybrid TLS 1.3 (feature `tls`):
/// `X25519MLKEM768` preferred, classical fallback. Reads `UKIAPI_HOST` /
/// `UKIAPI_PORT` like [`serve`], plus `UKIAPI_TLS_CERT` / `UKIAPI_TLS_KEY`
/// PEM paths. Plain [`serve`] remains for proxy-terminated deployments.
#[cfg(feature = "tls")]
pub async fn serve_tls(router: Router<()>, tls: TlsConfig) {
    env_logger::init();
    let host = std::env::var("UKIAPI_HOST").unwrap_or_else(|_| "127.0.0.1".into());
    let port = std::env::var("UKIAPI_PORT").unwrap_or_else(|_| "3000".into());
    let addr: std::net::SocketAddr = format!("{host}:{port}").parse().unwrap_or_else(|e| {
        error!("Invalid bind address {host}:{port}: {e}");
        std::process::exit(1);
    });
    let server_config = tls.server_config().unwrap_or_else(|e| {
        error!("TLS configuration failed: {e}");
        std::process::exit(1);
    });
    let config = axum_server::tls_rustls::RustlsConfig::from_config(server_config);
    let handle = axum_server::Handle::new();
    let shutdown = handle.clone();
    tokio::spawn(async move {
        if tokio::signal::ctrl_c().await.is_ok() {
            shutdown.graceful_shutdown(Some(std::time::Duration::from_secs(10)));
        }
    });
    info!("Listening on https://{addr} (TLS 1.3, X25519MLKEM768 preferred)");
    axum_server::bind_rustls(addr, config)
        .handle(handle)
        .serve(router.into_make_service_with_connect_info::<std::net::SocketAddr>())
        .await
        .unwrap();
}
