//! # aethr-licence
//!
//! Offline licensing without breaking the privacy promise.
//!
//! A licence is a small JSON document signed with Ed25519 and handed to the
//! user as a file. Verification is pure local cryptography: no activation
//! server, no device fingerprint, no phone-home. A customer who copies their
//! licence file to a second machine is trusted, because the product promise is
//! "nothing leaves your machine" and that has to include licence checks.
//!
//! 0.x is free and ships no enforcement; this crate exists so 1.0.0 does not
//! need a new subsystem. The payment model (PLAN D9/D12) is a one-time personal
//! licence plus per-seat team/enterprise and site licences, all of which are
//! just different [`Claims`] values signed with the same key.
//!
//! ## File format
//!
//! The file is a pretty-printed JSON object:
//!
//! ```json
//! {
//!   "keyId": "aethr-2026-1",
//!   "claims": {
//!     "licenceId": "AF-0001",
//!     "kind": "personal",
//!     "seats": 1,
//!     "issuedAt": 1764547200000,
//!     "expiresAt": null,
//!     "holder": "Ada Lovelace",
//!     "email": "ada@example.com"
//!   },
//!   "signature": "<base64 of the 64-byte Ed25519 signature>"
//! }
//! ```
//!
//! ## What exactly is signed
//!
//! The signature is **not** over the JSON bytes. JSON has no canonical form:
//! whitespace, key order, number spelling and escaping all vary between
//! serialisers and between versions of the same serialiser. Signing the text
//! would mean the app has to reproduce the seller's exact serialisation, and a
//! future field addition or a `serde_json` upgrade could silently invalidate
//! every licence already in the wild.
//!
//! Instead the signature covers an unambiguous, explicit byte string derived
//! from the parsed claim *values*. The message is, in order:
//!
//! 1. the literal ASCII domain separator `aethr-licence/1`;
//! 2. for each of the seven fields below, in this exact order, a record:
//!    `0x00`, the field name, `0x00`, the value's length in UTF-8 bytes as
//!    unpadded decimal ASCII, `0x00`, then the value's UTF-8 bytes.
//!
//! | # | field name  | value                                                     |
//! |---|-------------|-----------------------------------------------------------|
//! | 1 | `licenceId` | [`Claims::licence_id`]                                    |
//! | 2 | `kind`      | `personal`, `team` or `site` (lowercase)                  |
//! | 3 | `seats`     | [`Claims::seats`] in decimal                              |
//! | 4 | `issuedAt`  | [`Claims::issued_at`] in decimal                          |
//! | 5 | `expiresAt` | the literal `none`, or the timestamp in decimal           |
//! | 6 | `holder`    | [`Claims::holder`]                                        |
//! | 7 | `email`     | [`Claims::email`]                                         |
//!
//! The NUL separators and explicit byte lengths make the encoding injective:
//! no two distinct claim sets can produce the same message, so a tampered field
//! cannot be shifted into a neighbouring field. Because the message is built
//! from values, reformatting the document (re-indenting it, reordering its
//! JSON keys, moving the signature field) does not affect verification — only
//! the values matter.
//!
//! `kind` is spelled exactly as it appears in the document (`personal`,
//! `team`, `site`); any other spelling fails to deserialise and is rejected as
//! [`LicenceError::Malformed`]. `expiresAt` is `none` for a perpetual licence;
//! no decimal timestamp can collide with that literal.
//!
//! ## Verification order and failure modes
//!
//! [`verify`] parses the document, looks up `keyId` in the caller's trusted
//! table, checks the signature, rejects nonsensical claims (`seats == 0`),
//! then checks expiry. Every failure is a typed [`LicenceError`]; hostile input
//! (empty text, arbitrary bytes, deeply nested JSON, a short signature) is
//! rejected without panicking. Signature failure never falls back to "accept".
//!
//! ## Privacy trade
//!
//! There is no device binding. The same licence file verifies on any number of
//! machines, and that is deliberate: a licence check that fingerprints hardware
//! or calls home would be a data flow, and the product's promise is that there
//! is none. Enforcement therefore rests on honesty plus the invoice trail, not
//! on telemetry.

#![forbid(unsafe_code)]
#![deny(clippy::todo)]

use std::borrow::Cow;
use std::path::{Path, PathBuf};

use base64::engine::general_purpose::STANDARD;
use base64::Engine as _;
use ed25519_dalek::{Signature, Signer as _, SigningKey, VerifyingKey};
use serde::{Deserialize, Serialize};

// ---------------------------------------------------------------------------
// Public API
// ---------------------------------------------------------------------------

/// The signed content of a licence.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Claims {
    /// Opaque identifier, printed on the invoice.
    pub licence_id: String,
    /// Personal, team or site licence.
    pub kind: LicenceKind,
    /// Seats purchased. `1` for a personal licence.
    pub seats: u32,
    /// Issue time, unix milliseconds.
    pub issued_at: i64,
    /// Expiry time in unix milliseconds, or `None` for a perpetual licence.
    pub expires_at: Option<i64>,
    /// Person or organisation the licence was issued to.
    pub holder: String,
    /// Contact address for the licence holder.
    pub email: String,
}

/// Which product tier a licence grants.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LicenceKind {
    /// One person, one-time purchase.
    Personal,
    /// Per-seat team or enterprise licence.
    Team,
    /// Site licence, typically for an air-gapped organisation.
    Site,
}

impl LicenceKind {
    /// The spelling used in the document and in the signed message.
    fn as_str(self) -> &'static str {
        match self {
            Self::Personal => "personal",
            Self::Team => "team",
            Self::Site => "site",
        }
    }
}

/// A licence that has been parsed and whose signature checked out.
#[derive(Debug, Clone)]
pub struct Licence {
    /// The signed claims.
    pub claims: Claims,
    /// Identifier of the key that signed the licence.
    pub key_id: String,
}

/// Everything that can go wrong with a licence document.
#[derive(Debug, thiserror::Error)]
pub enum LicenceError {
    /// The document could not be read, parsed, or does not make sense.
    #[error("malformed licence: {0}")]
    Malformed(String),
    /// The document names a key the app does not trust.
    #[error("unknown licence key: {0}")]
    UnknownKey(String),
    /// The signature does not match the claims.
    #[error("licence signature is not valid")]
    BadSignature,
    /// The licence is past its expiry time.
    #[error("licence has expired")]
    Expired,
    /// The document contains no licence at all.
    #[error("licence document is empty")]
    Empty,
}

// ---------------------------------------------------------------------------
// Document shell
// ---------------------------------------------------------------------------

/// The on-disk envelope. Field order here defines the pretty-printed layout.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Envelope {
    key_id: String,
    claims: Claims,
    signature: String,
}

/// Borrowed variant used by [`sign`] so it does not have to clone the claims.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct EnvelopeRef<'a> {
    key_id: &'a str,
    claims: &'a Claims,
    signature: &'a str,
}

// ---------------------------------------------------------------------------
// Signing
// ---------------------------------------------------------------------------

/// Domain separator mixed into every signed message.
const SIGNING_DOMAIN: &[u8] = b"aethr-licence/1";

/// Sign a claims document.
///
/// Used by the seller's licence-issuing tool, never by the app. The result is
/// the complete pretty-printed JSON document, ready to be written to a file or
/// e-mailed to the customer.
///
/// Signing is deterministic: Ed25519 signatures are deterministic, so the same
/// claims, key id and key always produce the same document.
pub fn sign(
    claims: &Claims,
    key_id: &str,
    signing_key: &SigningKey,
) -> Result<String, LicenceError> {
    if key_id.trim().is_empty() {
        return Err(LicenceError::Malformed(
            "key id must not be empty".to_owned(),
        ));
    }

    let message = signing_message(claims);
    let signature = signing_key.sign(&message);
    let encoded = STANDARD.encode(signature.to_bytes());

    serde_json::to_string_pretty(&EnvelopeRef {
        key_id,
        claims,
        signature: &encoded,
    })
    .map_err(|err| LicenceError::Malformed(format!("could not encode licence: {err}")))
}

/// Build the exact byte string the signature covers. See the crate docs.
fn signing_message(claims: &Claims) -> Vec<u8> {
    let expires_at = match claims.expires_at {
        Some(value) => Cow::Owned(value.to_string()),
        None => Cow::Borrowed("none"),
    };

    let fields: [(&str, Cow<'_, str>); 7] = [
        ("licenceId", Cow::Borrowed(claims.licence_id.as_str())),
        ("kind", Cow::Borrowed(claims.kind.as_str())),
        ("seats", Cow::Owned(claims.seats.to_string())),
        ("issuedAt", Cow::Owned(claims.issued_at.to_string())),
        ("expiresAt", expires_at),
        ("holder", Cow::Borrowed(claims.holder.as_str())),
        ("email", Cow::Borrowed(claims.email.as_str())),
    ];

    let mut message = Vec::with_capacity(256);
    message.extend_from_slice(SIGNING_DOMAIN);
    for (name, value) in fields {
        push_field(&mut message, name, &value);
    }
    message
}

/// Append one length-prefixed record: `NUL name NUL len NUL value`.
fn push_field(message: &mut Vec<u8>, name: &str, value: &str) {
    message.push(0);
    message.extend_from_slice(name.as_bytes());
    message.push(0);
    message.extend_from_slice(value.len().to_string().as_bytes());
    message.push(0);
    message.extend_from_slice(value.as_bytes());
}

// ---------------------------------------------------------------------------
// Verification
// ---------------------------------------------------------------------------

/// Verify a licence file's text against a table of trusted public keys.
///
/// `now_ms` is the current time in unix milliseconds; a licence whose
/// `expiresAt` is less than or equal to `now_ms` is [`LicenceError::Expired`].
///
/// The trusted table maps key ids to public keys. A document naming an id that
/// is not present is [`LicenceError::UnknownKey`]. An empty table therefore
/// rejects everything, which is the safe default.
pub fn verify(
    document: &str,
    now_ms: i64,
    trusted: &[(&str, VerifyingKey)],
) -> Result<Licence, LicenceError> {
    if document.trim().is_empty() {
        return Err(LicenceError::Empty);
    }

    let envelope: Envelope = serde_json::from_str(document)
        .map_err(|err| LicenceError::Malformed(format!("could not parse licence: {err}")))?;

    let verifying_key = trusted
        .iter()
        .find(|(id, _)| *id == envelope.key_id)
        .map(|(_, key)| key)
        .ok_or_else(|| LicenceError::UnknownKey(envelope.key_id.clone()))?;

    // A signature that is not valid base64 or not exactly 64 bytes is a
    // structural problem, not a wrong signature; report it as malformed.
    let signature_bytes = STANDARD
        .decode(&envelope.signature)
        .map_err(|err| LicenceError::Malformed(format!("signature is not valid base64: {err}")))?;
    let signature = Signature::from_slice(&signature_bytes)
        .map_err(|err| LicenceError::Malformed(format!("signature is not 64 bytes: {err}")))?;

    let message = signing_message(&envelope.claims);
    verifying_key
        .verify_strict(&message, &signature)
        .map_err(|_| LicenceError::BadSignature)?;

    // The document is authentic from here on, so remaining checks are about
    // whether its contents are usable.
    if envelope.claims.seats == 0 {
        return Err(LicenceError::Malformed(
            "licence must grant at least one seat".to_owned(),
        ));
    }

    if let Some(expires_at) = envelope.claims.expires_at {
        if expires_at <= now_ms {
            return Err(LicenceError::Expired);
        }
    }

    Ok(Licence {
        claims: envelope.claims,
        key_id: envelope.key_id,
    })
}

// ---------------------------------------------------------------------------
// Locating and loading the file
// ---------------------------------------------------------------------------

/// Where the app looks for a licence.
///
/// On Windows this is `%APPDATA%\Aethr Flow\licence.json`. When `APPDATA` is
/// unset (or on other platforms) it falls back to `XDG_CONFIG_HOME`, then
/// `$HOME/.config`, then the system temporary directory, always appending
/// `Aethr Flow\licence.json`. The function never panics and never touches the
/// filesystem.
pub fn default_path() -> PathBuf {
    let base = if let Some(appdata) = std::env::var_os("APPDATA") {
        PathBuf::from(appdata)
    } else if let Some(config) = std::env::var_os("XDG_CONFIG_HOME") {
        PathBuf::from(config)
    } else if let Some(home) = std::env::var_os("HOME") {
        PathBuf::from(home).join(".config")
    } else {
        std::env::temp_dir()
    };

    base.join("Aethr Flow").join("licence.json")
}

/// Load and verify a licence file.
///
/// Returns `Ok(None)` when the file does not exist — an unlicensed install is
/// a normal state, not an error. A file that exists but cannot be read as a
/// valid licence returns `Err`.
pub fn load(
    path: &Path,
    now_ms: i64,
    trusted: &[(&str, VerifyingKey)],
) -> Result<Option<Licence>, LicenceError> {
    match std::fs::read_to_string(path) {
        Ok(document) => verify(&document, now_ms, trusted).map(Some),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(err) => Err(LicenceError::Malformed(format!(
            "could not read licence at {}: {err}",
            path.display()
        ))),
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    /// Fixed key material so tests are deterministic. Never use a seed like
    /// this outside tests: it is public.
    fn test_keys() -> (SigningKey, VerifyingKey) {
        let signing = SigningKey::from_bytes(&[7u8; 32]);
        let verifying = signing.verifying_key();
        (signing, verifying)
    }

    fn other_keys() -> (SigningKey, VerifyingKey) {
        let signing = SigningKey::from_bytes(&[9u8; 32]);
        let verifying = signing.verifying_key();
        (signing, verifying)
    }

    const KEY_ID: &str = "aethr-2026-1";
    const NOW: i64 = 1_800_000_000_000;

    fn claims(kind: LicenceKind, seats: u32, expires_at: Option<i64>) -> Claims {
        Claims {
            licence_id: "AF-0001".to_owned(),
            kind,
            seats,
            issued_at: 1_767_225_600_000,
            expires_at,
            holder: "Ada Lovelace".to_owned(),
            email: "ada@example.com".to_owned(),
        }
    }

    fn signed(claims: &Claims, signing: &SigningKey) -> String {
        match sign(claims, KEY_ID, signing) {
            Ok(document) => document,
            Err(err) => panic!("signing failed in test: {err}"),
        }
    }

    fn trusted(verifying: &VerifyingKey) -> Vec<(&str, VerifyingKey)> {
        vec![(KEY_ID, *verifying)]
    }

    fn expect_err(result: Result<Licence, LicenceError>) -> LicenceError {
        match result {
            Ok(licence) => panic!("expected an error, got {:?}", licence.claims),
            Err(err) => err,
        }
    }

    fn same_claims(left: &Claims, right: &Claims) -> bool {
        left.licence_id == right.licence_id
            && left.kind == right.kind
            && left.seats == right.seats
            && left.issued_at == right.issued_at
            && left.expires_at == right.expires_at
            && left.holder == right.holder
            && left.email == right.email
    }

    fn temp_path(label: &str) -> PathBuf {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let count = COUNTER.fetch_add(1, Ordering::Relaxed);
        std::env::temp_dir().join(format!(
            "aethr-licence-test-{}-{label}-{count}.json",
            std::process::id()
        ))
    }

    // -- round trips ------------------------------------------------------

    #[test]
    fn round_trip_personal() {
        let (signing, verifying) = test_keys();
        let claims = claims(LicenceKind::Personal, 1, None);
        let document = signed(&claims, &signing);

        let licence = match verify(&document, NOW, &trusted(&verifying)) {
            Ok(licence) => licence,
            Err(err) => panic!("verify failed: {err}"),
        };

        assert_eq!(licence.key_id, KEY_ID);
        assert!(same_claims(&licence.claims, &claims));
    }

    #[test]
    fn round_trip_team() {
        let (signing, verifying) = test_keys();
        let claims = claims(LicenceKind::Team, 25, Some(NOW + 86_400_000));
        let document = signed(&claims, &signing);

        let licence = match verify(&document, NOW, &trusted(&verifying)) {
            Ok(licence) => licence,
            Err(err) => panic!("verify failed: {err}"),
        };

        assert_eq!(licence.claims.kind, LicenceKind::Team);
        assert_eq!(licence.claims.seats, 25);
    }

    #[test]
    fn round_trip_site() {
        let (signing, verifying) = test_keys();
        let claims = claims(LicenceKind::Site, 500, Some(NOW + 365 * 86_400_000));
        let document = signed(&claims, &signing);

        let licence = match verify(&document, NOW, &trusted(&verifying)) {
            Ok(licence) => licence,
            Err(err) => panic!("verify failed: {err}"),
        };

        assert_eq!(licence.claims.kind, LicenceKind::Site);
        assert_eq!(licence.claims.seats, 500);
    }

    #[test]
    fn signing_is_deterministic() {
        let (signing, _) = test_keys();
        let claims = claims(LicenceKind::Personal, 1, None);
        assert_eq!(signed(&claims, &signing), signed(&claims, &signing));
    }

    #[test]
    fn document_is_pretty_printed_json_with_expected_fields() {
        let (signing, _) = test_keys();
        let document = signed(&claims(LicenceKind::Personal, 1, None), &signing);

        assert!(document.starts_with("{\n  \"keyId\""));
        assert!(document.contains("\"claims\""));
        assert!(document.contains("\"signature\""));
        assert!(document.contains("\"licenceId\""));
        assert!(document.contains("\"expiresAt\": null"));
        assert!(document.trim_end().ends_with('}'));
    }

    #[test]
    fn empty_key_id_is_rejected_when_signing() {
        let (signing, _) = test_keys();
        let claims = claims(LicenceKind::Personal, 1, None);
        assert!(matches!(
            sign(&claims, "  ", &signing),
            Err(LicenceError::Malformed(_))
        ));
    }

    // -- tampering --------------------------------------------------------

    #[test]
    fn tampered_seats_fail_signature() {
        let (signing, verifying) = test_keys();
        let document = signed(&claims(LicenceKind::Personal, 1, None), &signing);

        let mut value: serde_json::Value = match serde_json::from_str(&document) {
            Ok(value) => value,
            Err(err) => panic!("test document did not parse: {err}"),
        };
        value["claims"]["seats"] = serde_json::json!(999);
        let tampered = match serde_json::to_string_pretty(&value) {
            Ok(text) => text,
            Err(err) => panic!("could not reserialise: {err}"),
        };

        let err = expect_err(verify(&tampered, NOW, &trusted(&verifying)));
        assert!(matches!(err, LicenceError::BadSignature));
    }

    #[test]
    fn tampered_holder_fails_signature() {
        let (signing, verifying) = test_keys();
        let document = signed(&claims(LicenceKind::Team, 5, None), &signing);
        let tampered = document.replacen("Ada Lovelace", "Mallory", 1);

        let err = expect_err(verify(&tampered, NOW, &trusted(&verifying)));
        assert!(matches!(err, LicenceError::BadSignature));
    }

    #[test]
    fn tampered_signature_byte_fails() {
        let (signing, verifying) = test_keys();
        let document = signed(&claims(LicenceKind::Personal, 1, None), &signing);

        let mut value: serde_json::Value = match serde_json::from_str(&document) {
            Ok(value) => value,
            Err(err) => panic!("test document did not parse: {err}"),
        };
        let signature = match value["signature"].as_str() {
            Some(signature) => signature.to_owned(),
            None => panic!("signature missing"),
        };
        let replacement = if signature.starts_with('A') { 'B' } else { 'A' };
        let flipped = format!("{replacement}{}", &signature[1..]);
        value["signature"] = serde_json::Value::String(flipped);
        let tampered = match serde_json::to_string_pretty(&value) {
            Ok(text) => text,
            Err(err) => panic!("could not reserialise: {err}"),
        };

        let err = expect_err(verify(&tampered, NOW, &trusted(&verifying)));
        assert!(matches!(err, LicenceError::BadSignature));
    }

    #[test]
    fn wrong_public_key_under_same_id_fails() {
        let (signing, _) = test_keys();
        let (_, other_verifying) = other_keys();
        let document = signed(&claims(LicenceKind::Personal, 1, None), &signing);

        let err = expect_err(verify(&document, NOW, &trusted(&other_verifying)));
        assert!(matches!(err, LicenceError::BadSignature));
    }

    #[test]
    fn unknown_key_id_is_rejected() {
        let (signing, verifying) = test_keys();
        let document = signed(&claims(LicenceKind::Personal, 1, None), &signing);

        let err = expect_err(verify(&document, NOW, &[("a-different-key", verifying)]));
        match err {
            LicenceError::UnknownKey(id) => assert_eq!(id, KEY_ID),
            other => panic!("expected UnknownKey, got {other:?}"),
        }
    }

    #[test]
    fn empty_trusted_table_rejects_everything() {
        let (signing, _) = test_keys();
        let document = signed(&claims(LicenceKind::Personal, 1, None), &signing);
        assert!(matches!(
            expect_err(verify(&document, NOW, &[])),
            LicenceError::UnknownKey(_)
        ));
    }

    #[test]
    fn multiple_trusted_keys_work() {
        let (signing, verifying) = test_keys();
        let (other_signing, other_verifying) = other_keys();
        let table = [("old-key", other_verifying), (KEY_ID, verifying)];

        let document = signed(&claims(LicenceKind::Personal, 1, None), &signing);
        assert!(verify(&document, NOW, &table).is_ok());

        let other_document = match sign(
            &claims(LicenceKind::Team, 3, None),
            "old-key",
            &other_signing,
        ) {
            Ok(document) => document,
            Err(err) => panic!("signing failed: {err}"),
        };
        let licence = match verify(&other_document, NOW, &table) {
            Ok(licence) => licence,
            Err(err) => panic!("verify failed: {err}"),
        };
        assert_eq!(licence.key_id, "old-key");
    }

    #[test]
    fn reformatting_the_document_does_not_break_verification() {
        let (signing, verifying) = test_keys();
        let document = signed(&claims(LicenceKind::Team, 7, None), &signing);

        // Rebuild the same values with different key order and compact
        // formatting. The signature covers values, not JSON bytes.
        let mut value: serde_json::Value = match serde_json::from_str(&document) {
            Ok(value) => value,
            Err(err) => panic!("test document did not parse: {err}"),
        };
        value["extraIgnoredField"] = serde_json::json!(true);
        let compact = match serde_json::to_string(&value) {
            Ok(text) => text,
            Err(err) => panic!("could not reserialise: {err}"),
        };

        let licence = match verify(&compact, NOW, &trusted(&verifying)) {
            Ok(licence) => licence,
            Err(err) => panic!("verify failed after reformat: {err}"),
        };
        assert_eq!(licence.claims.seats, 7);
    }

    // -- time -------------------------------------------------------------

    #[test]
    fn expired_licence_is_rejected() {
        let (signing, verifying) = test_keys();
        let expired_at = NOW - 1;
        let document = signed(
            &claims(LicenceKind::Personal, 1, Some(expired_at)),
            &signing,
        );

        let err = expect_err(verify(&document, NOW, &trusted(&verifying)));
        assert!(matches!(err, LicenceError::Expired));
    }

    #[test]
    fn expiry_boundary_is_inclusive() {
        let (signing, verifying) = test_keys();
        let document = signed(&claims(LicenceKind::Personal, 1, Some(NOW)), &signing);

        let err = expect_err(verify(&document, NOW, &trusted(&verifying)));
        assert!(matches!(err, LicenceError::Expired));
    }

    #[test]
    fn future_expiry_is_valid() {
        let (signing, verifying) = test_keys();
        let document = signed(&claims(LicenceKind::Personal, 1, Some(NOW + 1)), &signing);
        assert!(verify(&document, NOW, &trusted(&verifying)).is_ok());
    }

    #[test]
    fn perpetual_licence_never_expires() {
        let (signing, verifying) = test_keys();
        let document = signed(&claims(LicenceKind::Personal, 1, None), &signing);

        assert!(verify(&document, NOW, &trusted(&verifying)).is_ok());
        assert!(verify(&document, i64::MAX, &trusted(&verifying)).is_ok());
    }

    #[test]
    fn zero_seats_is_malformed_even_when_signed() {
        let (signing, verifying) = test_keys();
        let document = signed(&claims(LicenceKind::Team, 0, None), &signing);

        let err = expect_err(verify(&document, NOW, &trusted(&verifying)));
        assert!(matches!(err, LicenceError::Malformed(_)));
    }

    // -- hostile input ----------------------------------------------------

    #[test]
    fn empty_document_is_empty() {
        let (_, verifying) = test_keys();
        assert!(matches!(
            expect_err(verify("", NOW, &trusted(&verifying))),
            LicenceError::Empty
        ));
    }

    #[test]
    fn whitespace_document_is_empty() {
        let (_, verifying) = test_keys();
        assert!(matches!(
            expect_err(verify("  \n\t\r\n ", NOW, &trusted(&verifying))),
            LicenceError::Empty
        ));
    }

    #[test]
    fn empty_object_is_malformed() {
        let (_, verifying) = test_keys();
        assert!(matches!(
            expect_err(verify("{}", NOW, &trusted(&verifying))),
            LicenceError::Malformed(_)
        ));
    }

    #[test]
    fn non_json_is_malformed() {
        let (_, verifying) = test_keys();
        for document in ["not a licence", "null", "[]", "\"a string\"", "42", "true"] {
            let err = expect_err(verify(document, NOW, &trusted(&verifying)));
            assert!(
                matches!(err, LicenceError::Malformed(_)),
                "input: {document}"
            );
        }
    }

    #[test]
    fn json_missing_fields_is_malformed() {
        let (_, verifying) = test_keys();
        let document = r#"{"keyId":"aethr-2026-1","claims":{"seats":1}}"#;
        assert!(matches!(
            expect_err(verify(document, NOW, &trusted(&verifying))),
            LicenceError::Malformed(_)
        ));
    }

    #[test]
    fn json_with_wrong_types_is_malformed() {
        let (_, verifying) = test_keys();
        let document = r#"{
            "keyId": "aethr-2026-1",
            "claims": {
                "licenceId": "AF-1",
                "kind": "personal",
                "seats": -1,
                "issuedAt": 0,
                "expiresAt": null,
                "holder": "Ada",
                "email": "ada@example.com"
            },
            "signature": "AAAA"
        }"#;
        assert!(matches!(
            expect_err(verify(document, NOW, &trusted(&verifying))),
            LicenceError::Malformed(_)
        ));
    }

    #[test]
    fn unknown_kind_is_malformed() {
        let (_, verifying) = test_keys();
        let document = r#"{
            "keyId": "aethr-2026-1",
            "claims": {
                "licenceId": "AF-1",
                "kind": "galactic",
                "seats": 1,
                "issuedAt": 0,
                "expiresAt": null,
                "holder": "Ada",
                "email": "ada@example.com"
            },
            "signature": "AAAA"
        }"#;
        assert!(matches!(
            expect_err(verify(document, NOW, &trusted(&verifying))),
            LicenceError::Malformed(_)
        ));
    }

    #[test]
    fn sixty_three_byte_signature_is_malformed() {
        let (signing, verifying) = test_keys();
        let document = signed(&claims(LicenceKind::Personal, 1, None), &signing);
        let mut value: serde_json::Value = match serde_json::from_str(&document) {
            Ok(value) => value,
            Err(err) => panic!("test document did not parse: {err}"),
        };

        let short = STANDARD.encode([0u8; 63]);
        value["signature"] = serde_json::Value::String(short);
        let tampered = match serde_json::to_string_pretty(&value) {
            Ok(text) => text,
            Err(err) => panic!("could not reserialise: {err}"),
        };

        assert!(matches!(
            expect_err(verify(&tampered, NOW, &trusted(&verifying))),
            LicenceError::Malformed(_)
        ));
    }

    #[test]
    fn invalid_base64_signature_is_malformed() {
        let (signing, verifying) = test_keys();
        let document = signed(&claims(LicenceKind::Personal, 1, None), &signing);
        let mut value: serde_json::Value = match serde_json::from_str(&document) {
            Ok(value) => value,
            Err(err) => panic!("test document did not parse: {err}"),
        };

        value["signature"] = serde_json::Value::String("!!! not base64 !!!".to_owned());
        let tampered = match serde_json::to_string_pretty(&value) {
            Ok(text) => text,
            Err(err) => panic!("could not reserialise: {err}"),
        };

        assert!(matches!(
            expect_err(verify(&tampered, NOW, &trusted(&verifying))),
            LicenceError::Malformed(_)
        ));
    }

    #[test]
    fn hundred_kilobytes_of_garbage_is_rejected() {
        let (_, verifying) = test_keys();
        let garbage = "aethr".repeat(20_000);
        assert_eq!(garbage.len(), 100_000);
        assert!(matches!(
            expect_err(verify(&garbage, NOW, &trusted(&verifying))),
            LicenceError::Malformed(_)
        ));
    }

    #[test]
    fn ten_kilobytes_of_random_bytes_is_rejected() {
        let (_, verifying) = test_keys();
        let mut state = 0x1234_5678_9abc_def0u64;
        let mut bytes = Vec::with_capacity(10_000);
        while bytes.len() < 10_000 {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            bytes.push((state & 0xFF) as u8);
        }
        let document = String::from_utf8_lossy(&bytes).into_owned();

        assert!(matches!(
            expect_err(verify(&document, NOW, &trusted(&verifying))),
            LicenceError::Malformed(_) | LicenceError::Empty
        ));
    }

    #[test]
    fn deeply_nested_json_is_rejected_without_overflow() {
        let (_, verifying) = test_keys();
        let mut document = String::new();
        document.push_str(&"[".repeat(50_000));
        document.push_str(&"]".repeat(50_000));

        assert!(matches!(
            expect_err(verify(&document, NOW, &trusted(&verifying))),
            LicenceError::Malformed(_)
        ));
    }

    #[test]
    fn deeply_nested_object_is_rejected_without_overflow() {
        let (_, verifying) = test_keys();
        let mut document = String::new();
        document.push_str(&"{\"a\":".repeat(10_000));
        document.push_str("null");
        document.push_str(&"}".repeat(10_000));

        assert!(matches!(
            expect_err(verify(&document, NOW, &trusted(&verifying))),
            LicenceError::Malformed(_)
        ));
    }

    #[test]
    fn nul_bytes_are_rejected() {
        let (_, verifying) = test_keys();
        assert!(matches!(
            expect_err(verify("\0\0\0\u{0}", NOW, &trusted(&verifying))),
            LicenceError::Malformed(_)
        ));
    }

    // -- loading ----------------------------------------------------------

    #[test]
    fn default_path_points_at_the_app_data_folder() {
        let path = default_path();
        assert!(path.ends_with(Path::new("Aethr Flow").join("licence.json")));
    }

    #[test]
    fn load_missing_path_returns_none() {
        let (_, verifying) = test_keys();
        let path = temp_path("missing");
        let _ = std::fs::remove_file(&path);

        let result = load(&path, NOW, &trusted(&verifying));
        assert!(matches!(result, Ok(None)));
    }

    #[test]
    fn load_good_file_returns_some() {
        let (signing, verifying) = test_keys();
        let claims = claims(LicenceKind::Team, 10, None);
        let document = signed(&claims, &signing);
        let path = temp_path("good");

        if let Err(err) = std::fs::write(&path, document) {
            panic!("could not write temp file: {err}");
        }
        let result = load(&path, NOW, &trusted(&verifying));
        let _ = std::fs::remove_file(&path);

        match result {
            Ok(Some(licence)) => {
                assert_eq!(licence.claims.seats, 10);
                assert_eq!(licence.key_id, KEY_ID);
            }
            other => panic!("expected Some, got {other:?}"),
        }
    }

    #[test]
    fn load_corrupt_file_returns_err() {
        let (_, verifying) = test_keys();
        let path = temp_path("corrupt");

        if let Err(err) = std::fs::write(&path, "{ this is not valid json") {
            panic!("could not write temp file: {err}");
        }
        let result = load(&path, NOW, &trusted(&verifying));
        let _ = std::fs::remove_file(&path);

        assert!(matches!(result, Err(LicenceError::Malformed(_))));
    }

    #[test]
    fn load_non_utf8_file_returns_err() {
        let (_, verifying) = test_keys();
        let path = temp_path("non-utf8");

        if let Err(err) = std::fs::write(&path, [0xFFu8, 0xFE, 0x00, 0x80]) {
            panic!("could not write temp file: {err}");
        }
        let result = load(&path, NOW, &trusted(&verifying));
        let _ = std::fs::remove_file(&path);

        assert!(matches!(result, Err(LicenceError::Malformed(_))));
    }

    #[test]
    fn load_expired_file_returns_err() {
        let (signing, verifying) = test_keys();
        let document = signed(&claims(LicenceKind::Personal, 1, Some(NOW - 1)), &signing);
        let path = temp_path("expired");

        if let Err(err) = std::fs::write(&path, document) {
            panic!("could not write temp file: {err}");
        }
        let result = load(&path, NOW, &trusted(&verifying));
        let _ = std::fs::remove_file(&path);

        assert!(matches!(result, Err(LicenceError::Expired)));
    }

    #[test]
    fn load_empty_file_returns_empty_error() {
        let (_, verifying) = test_keys();
        let path = temp_path("empty");

        if let Err(err) = std::fs::write(&path, "") {
            panic!("could not write temp file: {err}");
        }
        let result = load(&path, NOW, &trusted(&verifying));
        let _ = std::fs::remove_file(&path);

        assert!(matches!(result, Err(LicenceError::Empty)));
    }

    // -- the privacy trade -------------------------------------------------

    #[test]
    fn copied_licence_verifies_on_a_second_machine() {
        let (signing, verifying) = test_keys();
        let document = signed(&claims(LicenceKind::Personal, 1, None), &signing);

        // Machine one: fresh process, fresh trusted table.
        let first = verify(&document, NOW, &trusted(&verifying));
        // Machine two: the file was copied, nothing else travelled with it.
        let second = verify(&document, NOW, &trusted(&verifying));

        assert!(first.is_ok());
        assert!(second.is_ok());
        // No device binding, no fingerprint, no server: intentional.
    }

    // -- property-style fuzz ----------------------------------------------

    #[test]
    fn two_hundred_mutated_documents_never_panic() {
        let (signing, verifying) = test_keys();
        let claims = claims(LicenceKind::Team, 4, Some(NOW + 86_400_000));
        let document = signed(&claims, &signing);
        let table = trusted(&verifying);
        let mut bytes = document.into_bytes();

        let mut state = 0x2545_F491_4F6C_DD1Du64;
        let mut accepted = 0usize;

        for iteration in 0..200 {
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            let index = ((state >> 33) as usize) % bytes.len();
            let delta = ((state >> 11) & 0xFF) as u8 | 1;
            bytes[index] = bytes[index].wrapping_add(delta);

            let text = String::from_utf8_lossy(&bytes).into_owned();
            if let Ok(licence) = verify(&text, NOW, &table) {
                // Only whitespace/formatting mutations can survive; a value
                // change would have to break the signature.
                accepted += 1;
                assert!(
                    same_claims(&licence.claims, &claims),
                    "mutation {iteration} changed claims without a valid signature"
                );
            }
        }

        // Sanity: the loop actually ran and most mutations were rejected.
        assert!(accepted < 200);
    }
}
