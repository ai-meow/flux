//! Signing in a device without a keyboard, such as a television.
//!
//! The device asks for a short code and shows it. Someone already signed in
//! types that code on their phone or computer, and the device, which has been
//! asking in the meantime, receives a session of its own. The code only names
//! the request: the session goes to whoever holds the secret issued with it.

use std::{
    collections::HashMap,
    sync::Mutex,
    time::{Duration, Instant},
};

use argon2::password_hash::rand_core::{OsRng, RngCore};
use axum::{
    extract::State as AxumState,
    http::HeaderMap,
    response::{IntoResponse, Response},
    Extension, Json,
};
use serde::Deserialize;
use serde_json::json;

use crate::{
    auth::{self, User},
    error::{ApiResult, AppError},
    State,
};

const LIFETIME: Duration = Duration::from_secs(600);
/// Anyone can ask for a code, so only so many wait at once.
const MAX_WAITING: usize = 64;

struct Waiting {
    code: String,
    asked: Instant,
    approved_by: Option<i64>,
}

/// Devices waiting to be let in, by the hash of their secret. Kept in memory:
/// a restart only means showing a new code.
#[derive(Default)]
pub struct Devices(Mutex<HashMap<String, Waiting>>);

enum Claim {
    Unknown,
    Waiting,
    Approved(i64),
}

impl Devices {
    fn waiting(&self) -> std::sync::MutexGuard<'_, HashMap<String, Waiting>> {
        let mut waiting = self.0.lock().expect("devices mutex poisoned");
        waiting.retain(|_, device| device.asked.elapsed() < LIFETIME);
        waiting
    }

    /// A new code and the secret that goes with it.
    fn open(&self) -> Option<(String, String)> {
        let mut waiting = self.waiting();
        if waiting.len() >= MAX_WAITING {
            return None;
        }
        let code = loop {
            let code = format!("{:06}", OsRng.next_u32() % 1_000_000);
            if waiting.values().all(|device| device.code != code) {
                break code;
            }
        };
        let secret = auth::random_token();
        let device = Waiting {
            code: code.clone(),
            asked: Instant::now(),
            approved_by: None,
        };
        waiting.insert(auth::token_hash(&secret), device);
        Some((code, secret))
    }

    fn approve(&self, code: &str, user: i64) -> bool {
        let mut waiting = self.waiting();
        let device = waiting
            .values_mut()
            .find(|device| device.code == code && device.approved_by.is_none());
        device.map(|device| device.approved_by = Some(user)).is_some()
    }

    /// An approved request is handed over once, then forgotten.
    fn claim(&self, secret: &str) -> Claim {
        let mut waiting = self.waiting();
        let key = auth::token_hash(secret);
        match waiting.get(&key).map(|device| device.approved_by) {
            None => Claim::Unknown,
            Some(None) => Claim::Waiting,
            Some(Some(user)) => {
                waiting.remove(&key);
                Claim::Approved(user)
            }
        }
    }
}

/// The device's first call: a code to show, and a secret to keep.
pub async fn open(AxumState(state): AxumState<State>) -> ApiResult<Json<serde_json::Value>> {
    let (code, secret) = state.devices.open().ok_or(AppError::TooManyRequests)?;
    Ok(Json(
        json!({ "code": code, "secret": secret, "expiresIn": LIFETIME.as_secs() }),
    ))
}

#[derive(Deserialize)]
pub struct Secret {
    secret: String,
}

/// The device asks until someone approves its code, and then gets its session.
pub async fn claim(
    AxumState(state): AxumState<State>,
    headers: HeaderMap,
    Json(Secret { secret }): Json<Secret>,
) -> ApiResult<Response> {
    match state.devices.claim(&secret) {
        Claim::Unknown => Err(AppError::NotFound),
        Claim::Waiting => Ok(Json(json!({ "approved": false })).into_response()),
        Claim::Approved(user) => {
            let cookie = auth::start_session(&state, &headers, user).await?;
            Ok((cookie, Json(json!({ "approved": true }))).into_response())
        }
    }
}

#[derive(Deserialize)]
pub struct Code {
    code: String,
}

/// A signed-in user lets the device showing this code in, as themselves.
pub async fn approve(
    AxumState(state): AxumState<State>,
    Extension(user): Extension<User>,
    Json(Code { code }): Json<Code>,
) -> ApiResult<()> {
    // Guessing codes is throttled like guessing passwords.
    let guesses = format!("device code by {}", user.id);
    if state.throttle.locked(&guesses) {
        return Err(AppError::TooManyRequests);
    }
    let code: String = code.chars().filter(char::is_ascii_digit).collect();
    let found = state.devices.approve(&code, user.id);
    state.throttle.record(&guesses, found);
    if found {
        Ok(())
    } else {
        Err(AppError::BadRequest("no device is showing this code"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_device_gets_in_once_its_code_is_approved() {
        let devices = Devices::default();
        let (code, secret) = devices.open().unwrap();
        assert!(matches!(devices.claim(&secret), Claim::Waiting));
        assert!(matches!(devices.claim(&code), Claim::Unknown));

        assert!(!devices.approve("not the code", 7));
        assert!(devices.approve(&code, 7));
        // A code is spent by its first approval.
        assert!(!devices.approve(&code, 8));

        assert!(matches!(devices.claim(&secret), Claim::Approved(7)));
        assert!(matches!(devices.claim(&secret), Claim::Unknown));
    }

    #[test]
    fn only_so_many_devices_wait_at_once() {
        let devices = Devices::default();
        for _ in 0..MAX_WAITING {
            assert!(devices.open().is_some());
        }
        assert!(devices.open().is_none());
    }
}
