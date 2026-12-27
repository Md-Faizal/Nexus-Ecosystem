use base64::{engine::general_purpose::STANDARD, Engine};
use ring::{
    aead::{self, Aad, LessSafeKey, Nonce, UnboundKey},
    rand::{SecureRandom, SystemRandom},
};

const KEY_ENV: &str = "NEXUS_RESEND_KEY_ENCRYPTION_KEY";
const CIPHERTEXT_PREFIX: &str = "v1:";
const AAD: &[u8] = b"nexus-resend-api-key-v1";
const NONCE_LEN: usize = 12;

pub fn encrypt_resend_api_key(api_key: &str) -> Result<String, &'static str> {
    let key = encryption_key_from_env()?;
    encrypt_with_key(&key, api_key)
}

pub fn decrypt_resend_api_key(ciphertext: &str) -> Result<String, &'static str> {
    let key = encryption_key_from_env()?;
    decrypt_with_key(&key, ciphertext)
}

/// Encrypts an admin PAT so it can be revealed later by its owning admin account.
/// Uses `NEXUS_RESEND_KEY_ENCRYPTION_KEY` when available, otherwise derives a 32-byte key
/// via SHA-256 of the shared cluster `jwt_secret`.
pub fn encrypt_pat_token(token: &str, jwt_secret: &[u8]) -> Result<String, &'static str> {
    let key = pat_key(jwt_secret);
    encrypt_with_key(&key, token)
}

pub fn decrypt_pat_token(ciphertext: &str, jwt_secret: &[u8]) -> Result<String, &'static str> {
    let key = pat_key(jwt_secret);
    decrypt_with_key(&key, ciphertext)
}

fn pat_key(jwt_secret: &[u8]) -> [u8; 32] {
    if let Ok(k) = encryption_key_from_env() {
        return k;
    }
    use sha2::{Digest, Sha256};
    let mut h = Sha256::new();
    h.update(b"nexus-admin-pat-v1:");
    h.update(jwt_secret);
    h.finalize().into()
}

fn encryption_key_from_env() -> Result<[u8; 32], &'static str> {
    let encoded = std::env::var(KEY_ENV).map_err(|_| "Resend encryption key is not configured")?;
    let decoded = STANDARD
        .decode(encoded.trim())
        .map_err(|_| "Resend encryption key is invalid")?;
    decoded
        .try_into()
        .map_err(|_| "Resend encryption key must decode to 32 bytes")
}

fn encrypt_with_key(key_bytes: &[u8; 32], plaintext: &str) -> Result<String, &'static str> {
    let key = LessSafeKey::new(
        UnboundKey::new(&aead::AES_256_GCM, key_bytes)
            .map_err(|_| "Could not initialize Resend encryption")?,
    );
    let mut nonce_bytes = [0u8; NONCE_LEN];
    SystemRandom::new()
        .fill(&mut nonce_bytes)
        .map_err(|_| "Could not generate encryption nonce")?;

    let mut ciphertext = plaintext.as_bytes().to_vec();
    key.seal_in_place_append_tag(
        Nonce::assume_unique_for_key(nonce_bytes),
        Aad::from(AAD),
        &mut ciphertext,
    )
    .map_err(|_| "Could not encrypt Resend API key")?;

    let mut payload = nonce_bytes.to_vec();
    payload.extend_from_slice(&ciphertext);
    Ok(format!("{CIPHERTEXT_PREFIX}{}", STANDARD.encode(payload)))
}

fn decrypt_with_key(key_bytes: &[u8; 32], ciphertext: &str) -> Result<String, &'static str> {
    let encoded = ciphertext
        .strip_prefix(CIPHERTEXT_PREFIX)
        .ok_or("Unsupported encrypted Resend API key format")?;
    let mut payload = STANDARD
        .decode(encoded)
        .map_err(|_| "Encrypted Resend API key is invalid")?;
    if payload.len() < NONCE_LEN + aead::AES_256_GCM.tag_len() {
        return Err("Encrypted Resend API key is truncated");
    }

    let nonce_bytes: [u8; NONCE_LEN] = payload[..NONCE_LEN]
        .try_into()
        .map_err(|_| "Encrypted Resend API key nonce is invalid")?;
    let key = LessSafeKey::new(
        UnboundKey::new(&aead::AES_256_GCM, key_bytes)
            .map_err(|_| "Could not initialize Resend encryption")?,
    );
    let plaintext = key
        .open_in_place(
            Nonce::assume_unique_for_key(nonce_bytes),
            Aad::from(AAD),
            &mut payload[NONCE_LEN..],
        )
        .map_err(|_| "Encrypted Resend API key authentication failed")?;
    String::from_utf8(plaintext.to_vec()).map_err(|_| "Decrypted Resend API key is invalid")
}

#[cfg(test)]
mod tests {
    use super::{decrypt_with_key, encrypt_with_key};

    #[test]
    fn encrypted_key_round_trips_without_exposing_plaintext() {
        let key = [42u8; 32];
        let plaintext = "re_test_key_for_unit_tests";

        let encrypted = encrypt_with_key(&key, plaintext).expect("encryption should succeed");

        assert!(encrypted.starts_with("v1:"));
        assert!(!encrypted.contains(plaintext));
        assert_eq!(
            decrypt_with_key(&key, &encrypted).expect("decryption should succeed"),
            plaintext
        );
    }

    #[test]
    fn encrypted_key_rejects_tampering_and_wrong_keys() {
        let key = [42u8; 32];
        let wrong_key = [43u8; 32];
        let encrypted = encrypt_with_key(&key, "re_test_key_for_unit_tests")
            .expect("encryption should succeed");

        assert!(decrypt_with_key(&wrong_key, &encrypted).is_err());
        let tampered = format!("{encrypted}x");
        assert!(decrypt_with_key(&key, &tampered).is_err());
    }
}
