//! Post-quantum phase-1 demo (fictional secret, local only).
//!
//! Run: `cargo run -p ukiapi --features tls --example pq_demo`

use serde::{Deserialize, Serialize};
use ukiapi::crypto::{HmacKey, JwtAlgorithm, JwtKeyring, TokenSigner, TokenVerifier};

#[derive(Debug, Serialize, Deserialize)]
struct Claims {
    sub: String,
    exp: usize,
}

fn main() {
    #[cfg(feature = "tls")]
    println!("TLS kx groups: {:?}", ukiapi::tls::kx_group_names());
    #[cfg(not(feature = "tls"))]
    println!("TLS kx groups: enable --features tls");

    let keyring = JwtKeyring::new(
        HmacKey::new(
            "2026-12",
            JwtAlgorithm::HS384,
            "fictional-demo-secret-at-least-32-bytes",
        )
        .expect("demo secret is >=256 bits"),
    );
    let claims = Claims {
        sub: "demo-user".into(),
        exp: 9_999_999_999,
    };
    let token = keyring.sign(&claims).expect("sign");
    let header = jsonwebtoken::decode_header(&token).expect("header");
    println!("JWT alg={:?} kid={:?}", header.alg, header.kid);
    let verified: Claims = keyring.verify(&token).expect("verify");
    println!("verified sub={}", verified.sub);
    println!(
        "short secret rejected: {}",
        HmacKey::new("x", JwtAlgorithm::HS384, "short").is_err()
    );
}
