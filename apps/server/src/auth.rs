//! Accounts and sessions.
//!
//! Passwords are stored as Argon2id hashes. A session is a random token kept
//! in an HttpOnly cookie; the database only holds its SHA-256, so a leaked
//! database cannot be replayed as a login.

use std::{
    collections::HashMap,
    sync::{Mutex, OnceLock},
    time::{Duration, Instant},
};

use argon2::{
    password_hash::{
        rand_core::{OsRng, RngCore},
        PasswordHash, PasswordHasher, PasswordVerifier, SaltString,
    },
    Argon2,
};
use axum::{
    extract::{Request, State as AxumState},
    http::{header, HeaderMap, Method},
    middleware::Next,
    response::{IntoResponse, Response},
    Extension, Json,
};
use rusqlite::OptionalExtension;
use serde::Deserialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use crate::{
    error::{ApiResult, AppError},
    State,
};

const COOKIE: &str = "flux_session";
const SESSION_DAYS: u32 = 90;
const MAX_FAILURES: u32 = 5;
const LOCKOUT: Duration = Duration::from_secs(60);

#[derive(Clone)]
pub struct User {
    pub id: i64,
    pub name: String,
    pub admin: bool,
    pub prefs: Value,
    /// Hash of the session this request came with.
    session: String,
}

impl User {
    fn json(&self) -> Value {
        json!({ "id": self.id, "name": self.name, "admin": self.admin, "prefs": self.prefs })
    }
}

// --- Passwords ----------------------------------------------------------------

pub fn valid_name(name: &str) -> Result<&str, AppError> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > 32 || name.chars().any(char::is_control) {
        return Err(AppError::BadRequest("a name has 1 to 32 characters"));
    }
    Ok(name)
}

pub fn valid_password(password: &str) -> Result<(), AppError> {
    if !(8..=256).contains(&password.chars().count()) {
        return Err(AppError::BadRequest("a password has at least 8 characters"));
    }
    Ok(())
}

/// Argon2 is slow on purpose, so it runs off the async threads.
pub async fn hash_password(password: String) -> anyhow::Result<String> {
    tokio::task::spawn_blocking(move || {
        let salt = SaltString::generate(&mut OsRng);
        let hash = Argon2::default()
            .hash_password(password.as_bytes(), &salt)
            .map_err(|e| anyhow::anyhow!("{e}"))?;
        Ok(hash.to_string())
    })
    .await?
}

async fn verify_password(password: String, hash: Option<String>) -> anyhow::Result<bool> {
    // An unknown name still costs one verification, so timing does not reveal which names exist.
    static DUMMY: OnceLock<String> = OnceLock::new();
    Ok(tokio::task::spawn_blocking(move || {
        let known = hash.is_some();
        let hash = hash.unwrap_or_else(|| {
            DUMMY
                .get_or_init(|| {
                    let salt = SaltString::generate(&mut OsRng);
                    Argon2::default()
                        .hash_password(b"no such user", &salt)
                        .map(|h| h.to_string())
                        .unwrap_or_default()
                })
                .clone()
        });
        let matches =
            PasswordHash::new(&hash).is_ok_and(|h| Argon2::default().verify_password(password.as_bytes(), &h).is_ok());
        known && matches
    })
    .await?)
}

// --- Sessions -----------------------------------------------------------------

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

pub fn token_hash(token: &str) -> String {
    hex(&Sha256::digest(token.as_bytes()))
}

fn cookie_token(headers: &HeaderMap) -> Option<&str> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(';'))
        .find_map(|pair| pair.trim().strip_prefix(COOKIE)?.strip_prefix('='))
}

fn set_cookie(headers: &HeaderMap, token: &str, max_age: u32) -> [(header::HeaderName, String); 1] {
    // Behind HTTPS (directly or through a proxy) the cookie never travels in clear.
    let secure = headers.get("x-forwarded-proto").is_some_and(|proto| proto == "https");
    let secure = if secure { "; Secure" } else { "" };
    [(
        header::SET_COOKIE,
        format!("{COOKIE}={token}; Path=/; HttpOnly; SameSite=Lax; Max-Age={max_age}{secure}"),
    )]
}

/// 256 bits nobody can guess.
pub fn random_token() -> String {
    let mut bytes = [0u8; 32];
    OsRng.fill_bytes(&mut bytes);
    hex(&bytes)
}

pub async fn start_session(
    state: &State,
    headers: &HeaderMap,
    user_id: i64,
) -> ApiResult<[(header::HeaderName, String); 1]> {
    let token = random_token();
    let hash = token_hash(&token);
    state
        .db
        .call(move |conn| {
            conn.execute("DELETE FROM sessions WHERE expires_at <= datetime('now')", [])?;
            conn.execute(
                "INSERT INTO sessions (token_hash, user_id, expires_at) VALUES (?1, ?2, datetime('now', ?3))",
                (hash, user_id, format!("+{SESSION_DAYS} days")),
            )
        })
        .await?;
    Ok(set_cookie(headers, &token, SESSION_DAYS * 86_400))
}

async fn session_user(state: &State, headers: &HeaderMap) -> anyhow::Result<Option<User>> {
    let Some(session) = cookie_token(headers).map(token_hash) else {
        return Ok(None);
    };
    state
        .db
        .call(move |conn| {
            conn.query_row(
                "SELECT u.id, u.name, u.role, u.prefs FROM sessions s JOIN users u ON u.id = s.user_id
                 WHERE s.token_hash = ?1 AND s.expires_at > datetime('now') AND u.disabled = 0",
                [&session],
                |r| {
                    Ok(User {
                        id: r.get(0)?,
                        name: r.get(1)?,
                        admin: r.get::<_, String>(2)? == "admin",
                        prefs: serde_json::from_str(&r.get::<_, String>(3)?).unwrap_or_default(),
                        session: session.clone(),
                    })
                },
            )
            .optional()
        })
        .await
}

// --- Middleware -----------------------------------------------------------------

/// Everything behind this needs a signed-in user, available as `Extension<User>`.
pub async fn require_user(AxumState(state): AxumState<State>, mut req: Request, next: Next) -> ApiResult<Response> {
    let user = session_user(&state, req.headers())
        .await?
        .ok_or(AppError::Unauthorized)?;
    req.extensions_mut().insert(user);
    Ok(next.run(req).await)
}

pub async fn require_admin(Extension(user): Extension<User>, req: Request, next: Next) -> ApiResult<Response> {
    if !user.admin {
        return Err(AppError::Forbidden);
    }
    Ok(next.run(req).await)
}

/// Refuses requests that change something when a browser sends them from another site.
pub async fn same_origin(req: Request, next: Next) -> ApiResult<Response> {
    if !matches!(*req.method(), Method::GET | Method::HEAD | Method::OPTIONS) {
        let header = |name| {
            req.headers()
                .get(name)
                .and_then(|v: &header::HeaderValue| v.to_str().ok())
        };
        let host = header("x-forwarded-host").or(header("host")).unwrap_or_default();
        let foreign = match header("origin") {
            Some(origin) => origin
                .split_once("://")
                .is_none_or(|(_, origin_host)| origin_host != host),
            // Browsers that omit Origin still say where a request comes from.
            None => header("sec-fetch-site").is_some_and(|site| site != "same-origin" && site != "none"),
        };
        if foreign {
            return Err(AppError::Forbidden);
        }
    }
    Ok(next.run(req).await)
}

// --- Sign-in throttle -----------------------------------------------------------

/// Failed sign-ins per name: after a few, the name is locked for a minute.
#[derive(Default)]
pub struct Throttle(Mutex<HashMap<String, (u32, Instant)>>);

impl Throttle {
    pub fn locked(&self, name: &str) -> bool {
        let mut attempts = self.0.lock().expect("throttle mutex poisoned");
        attempts.retain(|_, (_, last)| last.elapsed() < LOCKOUT);
        attempts
            .get(name)
            .is_some_and(|(failures, _)| *failures >= MAX_FAILURES)
    }

    pub fn record(&self, name: &str, success: bool) {
        let mut attempts = self.0.lock().expect("throttle mutex poisoned");
        if success {
            attempts.remove(name);
        } else {
            let entry = attempts.entry(name.to_owned()).or_insert((0, Instant::now()));
            *entry = (entry.0 + 1, Instant::now());
        }
    }
}

// --- Handlers -------------------------------------------------------------------

/// Tells the web app which screen to show: first-run setup, sign-in, or the app.
pub async fn state(AxumState(state): AxumState<State>, headers: HeaderMap) -> ApiResult<Json<Value>> {
    let user = session_user(&state, &headers).await?;
    let empty = state
        .db
        .call(|conn| conn.query_row("SELECT NOT EXISTS (SELECT 1 FROM users)", [], |r| r.get::<_, bool>(0)))
        .await?;
    Ok(Json(json!({ "needsSetup": empty, "user": user.map(|u| u.json()) })))
}

#[derive(Deserialize)]
pub struct Credentials {
    name: String,
    password: String,
}

/// Creates the first account, an admin. Only works while there are no accounts.
pub async fn setup(
    AxumState(state): AxumState<State>,
    headers: HeaderMap,
    Json(c): Json<Credentials>,
) -> ApiResult<Response> {
    let name = valid_name(&c.name)?.to_owned();
    valid_password(&c.password)?;
    let hash = hash_password(c.password).await?;
    let created = state
        .db
        .call(move |conn| {
            conn.query_row(
                "INSERT INTO users (name, password_hash, role)
                 SELECT ?1, ?2, 'admin' WHERE NOT EXISTS (SELECT 1 FROM users) RETURNING id",
                (name, hash),
                |r| r.get::<_, i64>(0),
            )
            .optional()
        })
        .await?;
    let id = created.ok_or(AppError::Conflict("Flux is already set up"))?;
    Ok((start_session(&state, &headers, id).await?, ()).into_response())
}

pub async fn login(
    AxumState(state): AxumState<State>,
    headers: HeaderMap,
    Json(c): Json<Credentials>,
) -> ApiResult<Response> {
    let name = c.name.trim().to_lowercase();
    if state.throttle.locked(&name) {
        return Err(AppError::TooManyRequests);
    }
    let lookup = name.clone();
    let found = state
        .db
        .call(move |conn| {
            conn.query_row(
                "SELECT id, password_hash FROM users WHERE name = ?1 AND disabled = 0",
                [lookup],
                |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)),
            )
            .optional()
        })
        .await?;
    let (id, hash) = found.unzip();
    let ok = verify_password(c.password, hash).await?;
    state.throttle.record(&name, ok);
    match id {
        Some(id) if ok => Ok((start_session(&state, &headers, id).await?, ()).into_response()),
        // One answer for a wrong name and a wrong password.
        _ => Err(AppError::Unauthorized),
    }
}

pub async fn logout(
    AxumState(state): AxumState<State>,
    Extension(user): Extension<User>,
    headers: HeaderMap,
) -> ApiResult<Response> {
    state
        .db
        .call(move |conn| conn.execute("DELETE FROM sessions WHERE token_hash = ?1", [user.session]))
        .await?;
    Ok((set_cookie(&headers, "", 0), ()).into_response())
}

/// Per-user preferences, shared by every device the user signs in on.
pub async fn save_prefs(
    AxumState(state): AxumState<State>,
    Extension(user): Extension<User>,
    Json(prefs): Json<Value>,
) -> ApiResult<()> {
    let stored = prefs.to_string();
    if !prefs.is_object() || stored.len() > 4096 {
        return Err(AppError::BadRequest("preferences must be a small object"));
    }
    state
        .db
        .call(move |conn| conn.execute("UPDATE users SET prefs = ?1 WHERE id = ?2", (stored, user.id)))
        .await?;
    Ok(())
}

#[derive(Deserialize)]
pub struct PasswordChange {
    current: String,
    new: String,
}

/// Changing the password signs the user out everywhere else.
pub async fn change_password(
    AxumState(state): AxumState<State>,
    Extension(user): Extension<User>,
    Json(change): Json<PasswordChange>,
) -> ApiResult<()> {
    valid_password(&change.new)?;
    let id = user.id;
    let hash = state
        .db
        .call(move |conn| conn.query_row("SELECT password_hash FROM users WHERE id = ?1", [id], |r| r.get(0)))
        .await?;
    if !verify_password(change.current, Some(hash)).await? {
        return Err(AppError::BadRequest("the current password is wrong"));
    }
    let new_hash = hash_password(change.new).await?;
    state
        .db
        .call(move |conn| {
            conn.execute("UPDATE users SET password_hash = ?1 WHERE id = ?2", (new_hash, id))?;
            conn.execute(
                "DELETE FROM sessions WHERE user_id = ?1 AND token_hash != ?2",
                (id, user.session),
            )
        })
        .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_session_cookie_among_others() {
        let mut headers = HeaderMap::new();
        headers.insert(
            header::COOKIE,
            "theme=dark; flux_session=abc123; other=1".parse().unwrap(),
        );
        assert_eq!(cookie_token(&headers), Some("abc123"));
        headers.insert(header::COOKIE, "flux_session_old=zzz".parse().unwrap());
        assert_eq!(cookie_token(&headers), None);
    }

    #[test]
    fn locks_a_name_after_repeated_failures() {
        let throttle = Throttle::default();
        for _ in 0..MAX_FAILURES {
            assert!(!throttle.locked("felix"));
            throttle.record("felix", false);
        }
        assert!(throttle.locked("felix"));
        assert!(!throttle.locked("helene"));
        throttle.record("felix", true);
        assert!(!throttle.locked("felix"));
    }
}
