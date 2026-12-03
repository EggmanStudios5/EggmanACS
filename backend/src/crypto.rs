use argon2::{
    password_hash::{rand_core::OsRng, PasswordHash, PasswordHasher, PasswordVerifier, SaltString},
    Algorithm, Argon2, Params, Version,
};
use hmac::{Hmac, Mac};
use rand::RngCore;
use sha2::Sha256;

use crate::error::AppError;

type HmacSha256 = Hmac<Sha256>;

fn argon2_instance() -> Result<Argon2<'static>, AppError> {
    let params = Params::new(19_456, 2, 1, None)
        .map_err(|e| AppError::Internal(format!("Invalid Argon2 parameters: {e}")))?;
    Ok(Argon2::new(Algorithm::Argon2id, Version::V0x13, params))
}

pub fn hash_password(password: &str) -> Result<String, AppError> {
    let salt = SaltString::generate(&mut OsRng);
    let argon2 = argon2_instance()?;
    argon2
        .hash_password(password.as_bytes(), &salt)
        .map(|h| h.to_string())
        .map_err(|e| AppError::Internal(format!("Password hashing failed: {e}")))
}

pub fn verify_password(password: &str, hash: &str) -> Result<bool, AppError> {
    let parsed = PasswordHash::new(hash)
        .map_err(|e| AppError::Internal(format!("Invalid stored password hash: {e}")))?;
    let argon2 = argon2_instance()?;
    Ok(argon2.verify_password(password.as_bytes(), &parsed).is_ok())
}

pub fn normalize_uid(raw: &str) -> Result<String, AppError> {
    let cleaned: String = raw
        .chars()
        .filter(|c| !matches!(c, ':' | '-' | ' ' | '\t' | '\n' | '\r'))
        .collect();

    if cleaned.len() < 4 || cleaned.len() > 32 || !cleaned.len().is_multiple_of(2) {
        return Err(AppError::BadRequest(
            "Card UID must be an even-length hexadecimal string (4 to 32 hex chars)".to_string(),
        ));
    }

    if !cleaned.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(AppError::BadRequest(
            "Card UID contains non-hexadecimal characters".to_string(),
        ));
    }

    Ok(cleaned.to_ascii_uppercase())
}

pub fn hmac_sha256_hex(secret: &[u8], data: &[u8]) -> Result<String, AppError> {
    let mut mac = HmacSha256::new_from_slice(secret)
        .map_err(|e| AppError::Internal(format!("Invalid HMAC key: {e}")))?;
    mac.update(data);
    Ok(hex::encode(mac.finalize().into_bytes()))
}

pub fn hash_uid(secret: &[u8], normalized_uid: &str) -> Result<String, AppError> {
    hmac_sha256_hex(secret, normalized_uid.as_bytes())
}

pub fn mask_uid(normalized_uid: &str) -> String {
    let len = normalized_uid.len();
    if len <= 4 {
        return "*".repeat(len);
    }
    let suffix = &normalized_uid[len - 4..];
    format!("****{suffix}")
}

pub fn generate_random_hex(num_bytes: usize) -> String {
    let mut buf = vec![0u8; num_bytes];
    OsRng.fill_bytes(&mut buf);
    hex::encode(buf)
}

pub fn generate_device_token() -> String {
    format!("egm_dev_{}", generate_random_hex(32))
}

pub fn hash_device_token(secret: &[u8], raw_token: &str) -> Result<String, AppError> {
    hmac_sha256_hex(secret, raw_token.as_bytes())
}

pub fn sign_webhook_payload(secret: &str, timestamp: i64, body: &[u8]) -> Result<String, AppError> {
    let mut mac = HmacSha256::new_from_slice(secret.as_bytes())
        .map_err(|e| AppError::Internal(format!("Invalid webhook HMAC key: {e}")))?;
    mac.update(format!("{timestamp}.").as_bytes());
    mac.update(body);
    Ok(hex::encode(mac.finalize().into_bytes()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn password_hash_and_verify_roundtrip() {
        let hash = hash_password("correct-horse-battery-staple").expect("hash should succeed");
        assert!(hash.starts_with("$argon2id$"));
        assert!(verify_password("correct-horse-battery-staple", &hash).expect("verify ok"));
        assert!(!verify_password("wrong-password", &hash).expect("verify ok"));
    }

    #[test]
    fn uid_normalization_and_masking() {
        assert_eq!(normalize_uid("04:a1:b2:c3").expect("valid"), "04A1B2C3");
        assert_eq!(normalize_uid("04-a1 b2-c3").expect("valid"), "04A1B2C3");
        assert!(normalize_uid("123").is_err());
        assert!(normalize_uid("ZZ11").is_err());
        assert!(normalize_uid("12").is_err());

        assert_eq!(mask_uid("04A1B2C3"), "****B2C3");
        assert_eq!(mask_uid("ABCD"), "****");
    }

    #[test]
    fn hmac_uid_and_device_tokens_are_deterministic_and_unique() {
        let secret = b"super-secret-key-for-testing-only-32b";
        let h1 = hash_uid(secret, "04A1B2C3").expect("hmac");
        let h2 = hash_uid(secret, "04A1B2C3").expect("hmac");
        let h3 = hash_uid(secret, "04A1B2C4").expect("hmac");
        assert_eq!(h1, h2);
        assert_ne!(h1, h3);
        assert_eq!(h1.len(), 64);

        let t1 = generate_device_token();
        let t2 = generate_device_token();
        assert!(t1.starts_with("egm_dev_"));
        assert_ne!(t1, t2);
        assert_eq!(
            hash_device_token(secret, &t1).expect("hash"),
            hash_device_token(secret, &t1).expect("hash")
        );
    }

    #[test]
    fn webhook_signature_matches_expected_hmac() {
        let sig1 = sign_webhook_payload("whsec_test", 1700000000, br#"{"ok":true}"#).expect("sig");
        let sig2 = sign_webhook_payload("whsec_test", 1700000000, br#"{"ok":true}"#).expect("sig");
        let sig3 = sign_webhook_payload("whsec_test", 1700000001, br#"{"ok":true}"#).expect("sig");
        assert_eq!(sig1, sig2);
        assert_ne!(sig1, sig3);
        assert_eq!(sig1.len(), 64);
    }
}
