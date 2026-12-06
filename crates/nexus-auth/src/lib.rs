//! Nexus Central Auth — shared cryptographic & token primitives.
//! Extracted from `services/core-hub/src/auth/` for reuse across Control Plane, IdP, and Agents.

use argon2::{
    password_hash::{rand_core::OsRng, PasswordHash, PasswordHasher, PasswordVerifier, SaltString},
    Argon2,
};
use jsonwebtoken::{decode, encode, DecodingKey, EncodingKey, Header, Validation};
use rand::Rng;
use serde::{Deserialize, Serialize};
use std::sync::{Arc, OnceLock};
use tokio::sync::Semaphore;

fn argon2_semaphore() -> &'static Arc<Semaphore> {
    static SEM: OnceLock<Arc<Semaphore>> = OnceLock::new();
    SEM.get_or_init(|| {
        let permits = std::env::var("ARGON2_MAX_CONCURRENT")
            .ok()
            .and_then(|v| v.parse::<usize>().ok())
            .filter(|&n| n > 0)
            .unwrap_or_else(|| {
                std::thread::available_parallelism()
                    .map(|n| (n.get() * 2).max(2))
                    .unwrap_or(4)
            });
        Arc::new(Semaphore::new(permits))
    })
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TokenClaims {
    pub sub: String,
    pub email: String,
    pub name: String,
    pub roles: Vec<String>,
    pub token_version: i64,
    pub device_id: Option<String>,
    pub exp: usize,
    pub iat: usize,
    pub jti: String,
}

pub fn hash_password(password: &str) -> Result<String, String> {
    let salt = SaltString::generate(&mut OsRng);
    let argon2 = Argon2::default();
    argon2
        .hash_password(password.as_bytes(), &salt)
        .map(|h| h.to_string())
        .map_err(|e| format!("Password hashing failed: {}", e))
}

pub fn verify_password(password: &str, password_hash: &str) -> bool {
    let parsed_hash = match PasswordHash::new(password_hash) {
        Ok(h) => h,
        Err(_) => return false,
    };
    Argon2::default()
        .verify_password(password.as_bytes(), &parsed_hash)
        .is_ok()
}

pub async fn hash_password_async(password: String) -> Result<String, String> {
    let _permit = argon2_semaphore()
        .acquire()
        .await
        .map_err(|_| "Auth semaphore closed".to_string())?;
    tokio::task::spawn_blocking(move || hash_password(&password))
        .await
        .map_err(|e| format!("Blocking task join error: {}", e))?
}

pub async fn verify_password_async(password: String, password_hash: String) -> bool {
    let Ok(_permit) = argon2_semaphore().acquire().await else {
        return false;
    };
    tokio::task::spawn_blocking(move || verify_password(&password, &password_hash))
        .await
        .unwrap_or(false)
}

pub fn hash_security_answer(answer: &str) -> Result<String, String> {
    hash_password(&answer.trim().to_lowercase())
}

pub fn verify_security_answer(answer: &str, answer_hash: &str) -> bool {
    verify_password(&answer.trim().to_lowercase(), answer_hash)
}

pub fn generate_otp_code() -> String {
    let mut rng = rand::thread_rng();
    let num: u32 = rng.gen_range(100_000..=999_999);
    num.to_string()
}

pub fn generate_random_token(bytes_len: usize) -> String {
    let mut bytes = vec![0u8; bytes_len];
    rand::thread_rng().fill(&mut bytes[..]);
    hex::encode(bytes)
}

pub fn generate_pat_token() -> (String, String, String) {
    let secret = generate_random_token(32);
    let full_token = format!("nex_live_{}", secret);
    let prefix = format!("nex_live_{}...", &secret[..8]);
    let hash = sha256_hash(&full_token);
    (full_token, prefix, hash)
}

pub fn sha256_hash(data: &str) -> String {
    use sha2::{Digest, Sha256};
    let mut hasher = Sha256::new();
    hasher.update(data.as_bytes());
    hex::encode(hasher.finalize())
}

pub fn sign_jwt(claims: &TokenClaims, secret: &[u8]) -> Result<String, String> {
    let header = Header::default();
    encode(&header, claims, &EncodingKey::from_secret(secret))
        .map_err(|e| format!("JWT signing failed: {}", e))
}

pub fn verify_jwt(token: &str, secret: &[u8]) -> Result<TokenClaims, String> {
    let mut validation = Validation::default();
    validation.validate_exp = true;
    decode::<TokenClaims>(token, &DecodingKey::from_secret(secret), &validation)
        .map(|data| data.claims)
        .map_err(|e| format!("Invalid or expired JWT: {}", e))
}

pub fn verify_jwt_with_fallback(
    token: &str,
    primary_secret: &[u8],
    fallback_secret: &[u8],
) -> Result<TokenClaims, String> {
    match verify_jwt(token, primary_secret) {
        Ok(claims) => Ok(claims),
        Err(primary_err) => {
            if !fallback_secret.is_empty() && fallback_secret != primary_secret {
                verify_jwt(token, fallback_secret).map_err(|_| primary_err)
            } else {
                Err(primary_err)
            }
        }
    }
}

const USER_CODE_CHARS: &[u8] = b"BCDFGHJKLMNPQRSTVWXYZ23456789";

pub fn generate_user_code() -> String {
    let mut rng = rand::thread_rng();
    let mut part1 = String::with_capacity(4);
    let mut part2 = String::with_capacity(4);
    for _ in 0..4 {
        part1.push(USER_CODE_CHARS[rng.gen_range(0..USER_CODE_CHARS.len())] as char);
        part2.push(USER_CODE_CHARS[rng.gen_range(0..USER_CODE_CHARS.len())] as char);
    }
    format!("{}-{}", part1, part2)
}

pub fn normalize_user_code(input: &str) -> String {
    let cleaned: String = input
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect::<String>()
        .to_uppercase();
    if cleaned.len() == 8 {
        format!("{}-{}", &cleaned[0..4], &cleaned[4..8])
    } else {
        cleaned
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_password_hashing() {
        let pass = "SuperSecretPassword123!";
        let hash = hash_password(pass).unwrap();
        assert!(verify_password(pass, &hash));
        assert!(!verify_password("WrongPassword", &hash));
    }

    #[test]
    fn test_security_answer() {
        let hash = hash_security_answer("   Blueberry Muffin  ").unwrap();
        assert!(verify_security_answer("blueberry muffin", &hash));
        assert!(!verify_security_answer("chocolate chip", &hash));
    }

    #[test]
    fn test_otp_and_device_codes() {
        let otp = generate_otp_code();
        assert_eq!(otp.len(), 6);
        let code = generate_user_code();
        assert_eq!(code.len(), 9);
        assert_eq!(normalize_user_code("wdjb mjht"), "WDJB-MJHT");
    }

    #[test]
    fn test_jwt_roundtrip() {
        let secret = b"my_super_test_secret_key_1234567890";
        let now = chrono::Utc::now().timestamp() as usize;
        let claims = TokenClaims {
            sub: "usr_1".to_string(),
            email: "faizal@test.uk".to_string(),
            name: "Faizal".to_string(),
            roles: vec!["owner".to_string(), "admin".to_string()],
            token_version: 1,
            device_id: Some("dev_123".to_string()),
            exp: now + 3600,
            iat: now,
            jti: "uuid_test".to_string(),
        };
        let token = sign_jwt(&claims, secret).unwrap();
        let decoded = verify_jwt(&token, secret).unwrap();
        assert_eq!(decoded.sub, "usr_1");
    }
}
