use serde::{Deserialize, Serialize};
use ukiapi::crypto::{
    decode_jwt_legacy_hs256, AuthError, HmacKey, JwtAlgorithm, JwtKeyring, TokenSigner,
    TokenVerifier,
};
use ukiapi::{decode_jwt, encode_jwt};

const SECRET: &str = "fictional-test-secret-at-least-32-bytes";
const OLD_SECRET: &str = "fictional-old-secret-at-least-32-bytes!";

#[derive(Debug, Serialize, Deserialize, PartialEq)]
struct Claims {
    sub: String,
    exp: usize,
}

fn claims() -> Claims {
    Claims {
        sub: "user-1".into(),
        exp: 9_999_999_999,
    }
}

#[test]
fn short_secret_is_rejected() {
    let err = encode_jwt(&claims(), "short").unwrap_err();
    assert!(matches!(err, AuthError::WeakSecret { actual_bytes: 5 }));
    assert!(HmacKey::new("k1", JwtAlgorithm::HS512, [0u8; 31]).is_err());
    assert!(HmacKey::new("k1", JwtAlgorithm::HS512, [0u8; 32]).is_ok());
}

#[test]
fn hs384_and_hs512_roundtrip_with_kid() {
    for alg in [JwtAlgorithm::HS384, JwtAlgorithm::HS512] {
        let keyring = JwtKeyring::new(HmacKey::new("2026-12", alg, SECRET).unwrap());
        let token = keyring.sign(&claims()).unwrap();
        let header = jsonwebtoken::decode_header(&token).unwrap();
        assert_eq!(header.kid.as_deref(), Some("2026-12"));
        assert_eq!(format!("{:?}", header.alg), format!("{alg:?}"));
        assert_eq!(keyring.verify::<Claims>(&token).unwrap(), claims());
    }
}

#[test]
fn unknown_kid_is_rejected() {
    let issuer = JwtKeyring::new(HmacKey::new("other", JwtAlgorithm::HS384, SECRET).unwrap());
    let token = issuer.sign(&claims()).unwrap();
    let verifier = JwtKeyring::new(HmacKey::new("mine", JwtAlgorithm::HS384, SECRET).unwrap());
    assert!(matches!(
        verifier.verify::<Claims>(&token),
        Err(AuthError::UnknownKid(kid)) if kid == "other"
    ));
}

#[test]
fn rotation_old_key_still_verifies() {
    let old = HmacKey::new("2026-06", JwtAlgorithm::HS384, OLD_SECRET).unwrap();
    let token = JwtKeyring::new(old.clone()).sign(&claims()).unwrap();
    let current = JwtKeyring::new(HmacKey::new("2026-12", JwtAlgorithm::HS512, SECRET).unwrap())
        .add_verification_key(old);
    assert_eq!(current.verify::<Claims>(&token).unwrap(), claims());
}

#[test]
fn legacy_hs256_only_via_explicit_path() {
    // Pre-migration token: HS256, no kid, short secret.
    let header = jsonwebtoken::Header::default();
    let token = jsonwebtoken::encode(
        &header,
        &claims(),
        &jsonwebtoken::EncodingKey::from_secret(b"legacy"),
    )
    .unwrap();
    assert!(decode_jwt::<Claims>(&token, SECRET).is_err());
    assert_eq!(
        decode_jwt_legacy_hs256::<Claims>(&token, "legacy").unwrap(),
        claims()
    );
}
