# 🦀 UkiApi 🦀 

[![Tests](https://github.com/ukiapi/ukiapi/actions/workflows/ci.yml/badge.svg)](https://github.com/ukiapi/ukiapi/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/License-MIT-yellow.svg)](https://opensource.org/licenses/MIT)

**UkiApi** is a high-performance web framework for Rust, built on top of [Axum](https://github.com/tokio-rs/axum), focusing on ergonomics, automatic documentation, and type-safe data validation.

## ✨ Features

- 🚀 **High Performance:** Built on Axum and Tokio.
- 📝 **Automatic Documentation:** Built-in Swagger UI and ReDoc (via `schemars` and custom macros).
- ✅ **Data Validation:** Seamless integration with `validator` for request and query parameters.
- 🔗 **Type-Safe Routing:** Declarative routing using macros like `#[get]`, `#[post]`, etc.
- 🔁 **Hot Reload:** Automatic recompilation on file changes via `--reload`.
- 🧩 **Middleware:** Custom middleware, CORS, logging, compression, and timeout support.
- 📁 **Static Files & Uploads:** Built-in file serving and multipart upload handling.
- ⏳ **Background Tasks:** Schedule async tasks to run after the response is sent.
- 🛠️ **CLI Tooling:** Dedicated CLI for scaffolding and development.

## 🚀 Quick Start

### 1. Install the CLI

```bash
cargo install ukiapi
```

### 2. Create a new project

```bash
ukiapi new my-api
cd my-api
```

### 3. Run in development mode

```bash
ukiapi dev
```

Or with hot reload:

```bash
ukiapi dev --reload
```

Your API will be running at `http://localhost:3000`, with interactive docs at `http://localhost:3000/docs`.

## 📖 Example

```rust
use ukiapi::{get, post, routes, ValidatedJson};
use ukiapi::Json;
use serde::{Deserialize, Serialize};
use validator::Validate;
use schemars::JsonSchema;

#[derive(Clone)]
pub struct AppState {}

#[derive(Serialize, Deserialize, Validate, JsonSchema)]
pub struct CreateItem {
    #[validate(length(min = 1))]
    name: String,
}

#[get("/hello")]
pub async fn hello() -> &'static str {
    "Hello from UkiApi!"
}

#[post("/items")]
pub async fn create_item(ValidatedJson(payload): ValidatedJson<CreateItem>) -> Json<serde_json::Value> {
    Json(json!({ "item": payload.name }))
}

#[ukiapi::main]
async fn main() {
    let state = AppState {};

    routes![AppState,
        hello_route().with_state::<AppState>(),
        create_item_route().with_state::<AppState>()
    ]
    .serve(state)
    .await;
}
```

## 🔐 Post-quantum migration (phase 1)

- **TLS:** enable the `tls` feature and call `serve_tls(router, TlsConfig::from_env()?)`
  with `UKIAPI_TLS_CERT`/`UKIAPI_TLS_KEY` PEM paths. Termination is TLS 1.3
  only, preferring the hybrid post-quantum group `X25519MLKEM768`
  (ML-KEM-768, FIPS 203) via rustls/aws-lc-rs, with classical
  `X25519`/`SECP256R1` fallback. Certificates remain classical until
  public WebPKI issues ML-DSA certificates. If TLS terminates at a
  proxy/CDN, enable `X25519MLKEM768` there and keep plain `serve`.
- **JWT:** new tokens are HS384 (or HS512 via `JWT_ALG`) with a `kid`
  header; `JWT_SECRET` must be at least 256 bits and has no fallback.
  `JwtKeyring` supports rotation (sign with the current key, verify with
  previous keys) behind `TokenSigner`/`TokenVerifier` traits, so a
  future ML-DSA signer can dual-run without handler changes.
  Pre-migration HS256 tokens verify only through the explicit
  `decode_jwt_legacy_hs256` path during the rotation window.
- **Demo:** `cargo run -p ukiapi --features tls --example pq_demo`
  (fictional secret, local only).

## 🏗️ Project Structure

- `ukiapi`: Core library providing routing, extractors, and types.
- `ukiapi-macros`: Procedural macros for routing and models.
- `ukiapi` (CLI): Command-line interface for managing UkiApi projects.
- `example`: A reference implementation demonstrating all features.

## 🤝 Contributing

We welcome contributions! Please see our [Contributing Guidelines](CONTRIBUTING.md) for details.

## ⚖️ License

MIT
