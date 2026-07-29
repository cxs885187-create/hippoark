use std::collections::HashMap;
use std::sync::RwLock;

use argon2::password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString};
use argon2::{Algorithm, Argon2, Params, Version};
use axum::http::{HeaderMap, HeaderValue, header};
use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};
use thiserror::Error;
use uuid::Uuid;

use crate::state::new_session_token;

pub const RESEARCHER_COOKIE: &str = "hippo_researcher_session";
pub const ELDER_PAIRING_COOKIE: &str = "hippo_elder_pairing";

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ResearcherCredentials {
    pub researcher_id: String,
    password_hash: String,
}

impl ResearcherCredentials {
    pub fn new(researcher_id: impl Into<String>, password: &str) -> Result<Self, AuthError> {
        let salt_source = Uuid::new_v4().to_string();
        let salt = SaltString::encode_b64(salt_source.as_bytes())
            .map_err(|_| AuthError::PasswordHashFailed)?;
        let argon2 = Argon2::new(Algorithm::Argon2id, Version::V0x13, Params::default());
        let password_hash = argon2
            .hash_password(password.as_bytes(), &salt)
            .map_err(|_| AuthError::PasswordHashFailed)?
            .to_string();

        Ok(Self {
            researcher_id: researcher_id.into(),
            password_hash,
        })
    }

    pub fn verify(&self, password: &str) -> bool {
        let Ok(parsed_hash) = PasswordHash::new(&self.password_hash) else {
            return false;
        };
        Argon2::default()
            .verify_password(password.as_bytes(), &parsed_hash)
            .is_ok()
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct ResearcherSession {
    pub researcher_id: String,
    pub expires_at: DateTime<Utc>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct ElderSession {
    pub session_id: String,
    pub expires_at: DateTime<Utc>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct PairingCode {
    session_id: String,
    expires_at: DateTime<Utc>,
    consumed: bool,
}

#[derive(Default)]
pub struct SessionStore {
    sessions: RwLock<HashMap<String, ResearcherSession>>,
    elder_sessions: RwLock<HashMap<String, ElderSession>>,
    pairing_codes: RwLock<HashMap<String, PairingCode>>,
}

impl SessionStore {
    pub fn create_researcher_session(&self, researcher_id: impl Into<String>) -> String {
        let token = new_session_token();
        self.sessions.write().expect("session lock").insert(
            token.clone(),
            ResearcherSession {
                researcher_id: researcher_id.into(),
                expires_at: Utc::now() + researcher_session_ttl(),
            },
        );
        token
    }

    pub fn get_researcher_session(&self, token: &str) -> Option<ResearcherSession> {
        let session = self
            .sessions
            .read()
            .expect("session lock")
            .get(token)
            .cloned()?;
        if session.expires_at <= Utc::now() {
            self.sessions.write().expect("session lock").remove(token);
            return None;
        }
        Some(session)
    }

    pub fn create_pairing_code(&self, session_id: impl Into<String>) -> String {
        self.create_pairing_code_with_ttl(session_id, Utc::now() + pairing_code_ttl())
    }

    fn create_pairing_code_with_ttl(
        &self,
        session_id: impl Into<String>,
        expires_at: DateTime<Utc>,
    ) -> String {
        let code = Uuid::new_v4().simple().to_string();
        self.pairing_codes
            .write()
            .expect("pairing code lock")
            .insert(
                code.clone(),
                PairingCode {
                    session_id: session_id.into(),
                    expires_at,
                    consumed: false,
                },
            );
        code
    }

    pub fn exchange_pairing_code(&self, code: &str) -> Option<String> {
        let session_id = {
            let mut pairing_codes = self.pairing_codes.write().expect("pairing code lock");
            let pairing_code = pairing_codes.remove(code)?;
            if pairing_code.consumed || pairing_code.expires_at <= Utc::now() {
                return None;
            }
            pairing_code.session_id.clone()
        };

        let token = new_session_token();
        self.elder_sessions
            .write()
            .expect("elder session lock")
            .insert(
                token.clone(),
                ElderSession {
                    session_id,
                    expires_at: Utc::now() + elder_session_ttl(),
                },
            );
        Some(token)
    }

    pub fn get_elder_session(&self, token: &str) -> Option<ElderSession> {
        let session = self
            .elder_sessions
            .read()
            .expect("elder session lock")
            .get(token)
            .cloned()?;
        if session.expires_at <= Utc::now() {
            self.elder_sessions
                .write()
                .expect("elder session lock")
                .remove(token);
            return None;
        }
        Some(session)
    }
}

fn researcher_session_ttl() -> Duration {
    Duration::hours(12)
}

fn elder_session_ttl() -> Duration {
    Duration::hours(2)
}

fn pairing_code_ttl() -> Duration {
    Duration::minutes(5)
}

#[derive(Clone, Debug, Eq, Error, PartialEq)]
pub enum AuthError {
    #[error("password hash failed")]
    PasswordHashFailed,
}

pub fn find_researcher_cookie(headers: &HeaderMap) -> Option<&str> {
    find_cookie(headers, RESEARCHER_COOKIE)
}

pub fn find_elder_pairing_cookie(headers: &HeaderMap) -> Option<&str> {
    find_cookie(headers, ELDER_PAIRING_COOKIE)
}

pub fn researcher_set_cookie(token: &str) -> HeaderValue {
    HeaderValue::from_str(&format!(
        "{RESEARCHER_COOKIE}={token}; Path=/; HttpOnly; SameSite=Strict"
    ))
    .expect("valid cookie")
}

pub fn elder_set_cookie(token: &str) -> HeaderValue {
    HeaderValue::from_str(&format!(
        "{ELDER_PAIRING_COOKIE}={token}; Path=/; HttpOnly; SameSite=Strict"
    ))
    .expect("valid cookie")
}

pub fn json_content_type() -> (header::HeaderName, HeaderValue) {
    (
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/json; charset=utf-8"),
    )
}

fn find_cookie<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    let header = headers.get(header::COOKIE)?.to_str().ok()?;
    header.split(';').find_map(|piece| {
        let piece = piece.trim();
        let (cookie_name, cookie_value) = piece.split_once('=')?;
        (cookie_name == name).then_some(cookie_value)
    })
}

#[cfg(test)]
mod tests {
    use chrono::{Duration, Utc};

    use super::*;

    #[test]
    fn expired_pairing_code_cannot_be_exchanged() {
        let store = SessionStore::default();
        let code =
            store.create_pairing_code_with_ttl("session-a", Utc::now() - Duration::seconds(1));

        assert!(store.exchange_pairing_code(&code).is_none());
    }
}
