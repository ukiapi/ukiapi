//! Crypto-agility for token signing.
//!
//! Phase 1 of the post-quantum migration: symmetric JWTs move from HS256
//! with an unbounded secret to HS384/HS512 with a >=256-bit secret and a
//! `kid`-addressed keyring, behind [`TokenSigner`]/[`TokenVerifier`] traits.
//! A future ML-DSA (FIPS 204) signer can implement the same traits and be
//! dual-run during cutover without touching handlers. HS384/HS512 are
//! symmetric, so Grover only halves effective strength; the urgent
//! harvest-now-decrypt-later surface is TLS key exchange (see `tls` feature).

use jsonwebtoken::{
    decode, decode_header, encode, Algorithm, DecodingKey, EncodingKey, Header, Validation,
};
use serde::{de::DeserializeOwned, Serialize};
use std::collections::HashMap;
use std::fmt;

/// Minimum accepted HMAC secret length: 256 bits.
pub const MIN_SECRET_BYTES: usize = 32;

/// Errors from token signing/verification.
#[derive(Debug)]
pub enum AuthError {
    /// Secret shorter than [`MIN_SECRET_BYTES`].
    WeakSecret { actual_bytes: usize },
    /// Token header has no `kid` and legacy no-kid tokens are not allowed.
    MissingKid,
    /// Token `kid` is not in the keyring.
    UnknownKid(String),
    /// Token algorithm does not match the key's algorithm.
    AlgorithmMismatch {
        expected: JwtAlgorithm,
        actual: String,
    },
    /// Underlying JWT encode/decode failure.
    Jwt(jsonwebtoken::errors::Error),
}

impl fmt::Display for AuthError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::WeakSecret { actual_bytes } => write!(
                f,
                "JWT secret too short: {actual_bytes} bytes, need at least {MIN_SECRET_BYTES} (256 bits)"
            ),
            Self::MissingKid => write!(f, "token header is missing kid"),
            Self::UnknownKid(kid) => write!(f, "unknown kid: {kid}"),
            Self::AlgorithmMismatch { expected, actual } => {
                write!(f, "algorithm mismatch: expected {expected:?}, got {actual}")
            }
            Self::Jwt(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for AuthError {}

impl From<jsonwebtoken::errors::Error> for AuthError {
    fn from(e: jsonwebtoken::errors::Error) -> Self {
        Self::Jwt(e)
    }
}

/// HMAC JWT algorithms supported for new tokens. HS256 is deliberately
/// absent: it is only accepted through the explicit legacy decode path.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JwtAlgorithm {
    HS384,
    HS512,
}

impl JwtAlgorithm {
    fn to_jsonwebtoken(self) -> Algorithm {
        match self {
            Self::HS384 => Algorithm::HS384,
            Self::HS512 => Algorithm::HS512,
        }
    }

    /// Parse `HS384`/`HS512` (case-insensitive), e.g. from `JWT_ALG`.
    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_uppercase().as_str() {
            "HS384" => Some(Self::HS384),
            "HS512" => Some(Self::HS512),
            _ => None,
        }
    }
}

/// Anything that can sign claims into a token.
pub trait TokenSigner {
    /// Sign `claims`, returning the compact token.
    fn sign<T: Serialize>(&self, claims: &T) -> Result<String, AuthError>;
}

/// Anything that can verify a token back into claims.
pub trait TokenVerifier {
    /// Verify signature/expiry and return the claims.
    fn verify<T: DeserializeOwned>(&self, token: &str) -> Result<T, AuthError>;
}

/// One HMAC key, addressed by `kid`.
#[derive(Clone)]
pub struct HmacKey {
    kid: String,
    algorithm: JwtAlgorithm,
    secret: Vec<u8>,
}

impl HmacKey {
    /// Create a key. Rejects secrets shorter than 256 bits.
    pub fn new(
        kid: impl Into<String>,
        algorithm: JwtAlgorithm,
        secret: impl AsRef<[u8]>,
    ) -> Result<Self, AuthError> {
        let secret = secret.as_ref();
        if secret.len() < MIN_SECRET_BYTES {
            return Err(AuthError::WeakSecret {
                actual_bytes: secret.len(),
            });
        }
        Ok(Self {
            kid: kid.into(),
            algorithm,
            secret: secret.to_vec(),
        })
    }

    /// Key id written into the token header.
    pub fn kid(&self) -> &str {
        &self.kid
    }

    /// Algorithm this key signs/verifies with.
    pub fn algorithm(&self) -> JwtAlgorithm {
        self.algorithm
    }
}

impl TokenSigner for HmacKey {
    fn sign<T: Serialize>(&self, claims: &T) -> Result<String, AuthError> {
        let mut header = Header::new(self.algorithm.to_jsonwebtoken());
        header.kid = Some(self.kid.clone());
        Ok(encode(
            &header,
            claims,
            &EncodingKey::from_secret(&self.secret),
        )?)
    }
}

impl TokenVerifier for HmacKey {
    fn verify<T: DeserializeOwned>(&self, token: &str) -> Result<T, AuthError> {
        let validation = Validation::new(self.algorithm.to_jsonwebtoken());
        Ok(decode::<T>(token, &DecodingKey::from_secret(&self.secret), &validation)?.claims)
    }
}

/// A signing key plus verification keys by `kid`, for rotation: issue with
/// the current key, keep verifying with previous keys until their tokens
/// expire (24h in this framework), then drop them.
pub struct JwtKeyring {
    signing: HmacKey,
    verification: HashMap<String, HmacKey>,
    allow_legacy_no_kid: bool,
}

impl JwtKeyring {
    /// Keyring that signs and verifies with `signing`.
    pub fn new(signing: HmacKey) -> Self {
        let mut verification = HashMap::new();
        verification.insert(signing.kid.clone(), signing.clone());
        Self {
            signing,
            verification,
            allow_legacy_no_kid: false,
        }
    }

    /// Add a previous key that may still verify (but not sign).
    pub fn add_verification_key(mut self, key: HmacKey) -> Self {
        self.verification.insert(key.kid.clone(), key);
        self
    }

    /// Accept pre-keyring tokens without `kid`, verifying them with the
    /// signing key. Explicit opt-in for the rotation window only.
    pub fn allow_legacy_no_kid(mut self, allow: bool) -> Self {
        self.allow_legacy_no_kid = allow;
        self
    }

    /// Build from environment: `JWT_SECRET` (>=256 bits, required),
    /// `JWT_KID` (default `"default"`), `JWT_ALG` (`HS384` default or
    /// `HS512`), `JWT_ALLOW_LEGACY_NO_KID=1` for the rotation window.
    pub fn from_env() -> Result<Self, AuthError> {
        let secret = std::env::var("JWT_SECRET").unwrap_or_default();
        let kid = std::env::var("JWT_KID").unwrap_or_else(|_| "default".to_string());
        let algorithm = std::env::var("JWT_ALG")
            .ok()
            .and_then(|s| JwtAlgorithm::parse(&s))
            .unwrap_or(JwtAlgorithm::HS384);
        let allow = std::env::var("JWT_ALLOW_LEGACY_NO_KID").is_ok_and(|v| v == "1");
        Ok(Self::new(HmacKey::new(kid, algorithm, secret)?).allow_legacy_no_kid(allow))
    }
}

impl TokenSigner for JwtKeyring {
    fn sign<T: Serialize>(&self, claims: &T) -> Result<String, AuthError> {
        self.signing.sign(claims)
    }
}

impl TokenVerifier for JwtKeyring {
    fn verify<T: DeserializeOwned>(&self, token: &str) -> Result<T, AuthError> {
        let header = decode_header(token)?;
        let key = match &header.kid {
            Some(kid) => self
                .verification
                .get(kid)
                .ok_or_else(|| AuthError::UnknownKid(kid.clone()))?,
            None if self.allow_legacy_no_kid => &self.signing,
            None => return Err(AuthError::MissingKid),
        };
        if header.alg != key.algorithm.to_jsonwebtoken() {
            return Err(AuthError::AlgorithmMismatch {
                expected: key.algorithm,
                actual: format!("{:?}", header.alg),
            });
        }
        key.verify(token)
    }
}

/// Explicit legacy path: verify a pre-migration HS256 token. New code must
/// use [`JwtKeyring`]; this exists only for the rotation window.
pub fn decode_jwt_legacy_hs256<T: DeserializeOwned>(
    token: &str,
    secret: &str,
) -> Result<T, AuthError> {
    let validation = Validation::new(Algorithm::HS256);
    Ok(decode::<T>(
        token,
        &DecodingKey::from_secret(secret.as_ref()),
        &validation,
    )?
    .claims)
}
