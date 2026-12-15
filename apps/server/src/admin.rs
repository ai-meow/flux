//! What only admins can do: manage accounts and server-wide settings.

use axum::{
    extract::{Path, State as AxumState},
    Extension, Json,
};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::{
    auth::{hash_password, valid_name, valid_password, User},
    error::{ApiResult, AppError},
    settings::Settings,
    State,
};

pub async fn users(AxumState(state): AxumState<State>) -> ApiResult<Json<Vec<Value>>> {
    let users = state
        .db
        .call(|conn| {
            conn.prepare("SELECT id, name, role, disabled, created_at FROM users ORDER BY name")?
                .query_map([], |r| {
                    Ok(json!({
                        "id": r.get::<_, i64>(0)?,
                        "name": r.get::<_, String>(1)?,
                        "admin": r.get::<_, String>(2)? == "admin",
                        "disabled": r.get::<_, bool>(3)?,
                        "createdAt": r.get::<_, String>(4)?,
                    }))
                })?
                .collect()
        })
        .await?;
    Ok(Json(users))
}

#[derive(Deserialize)]
pub struct NewUser {
    name: String,
    password: String,
    #[serde(default)]
    admin: bool,
}

pub async fn create_user(AxumState(state): AxumState<State>, Json(new): Json<NewUser>) -> ApiResult<()> {
    let name = valid_name(&new.name)?.to_owned();
    valid_password(&new.password)?;
    let hash = hash_password(new.password).await?;
    let role = if new.admin { "admin" } else { "user" };
    let inserted = state
        .db
        .call(move |conn| {
            conn.execute(
                "INSERT OR IGNORE INTO users (name, password_hash, role) VALUES (?1, ?2, ?3)",
                (name, hash, role),
            )
        })
        .await?;
    if inserted == 0 {
        return Err(AppError::Conflict("that name is taken"));
    }
    Ok(())
}

#[derive(Deserialize)]
pub struct UserChange {
    password: Option<String>,
    admin: Option<bool>,
    disabled: Option<bool>,
}

const LAST_ADMIN: AppError = AppError::Conflict("Flux needs at least one active admin");

/// Whether another active admin exists besides `id`.
async fn other_admin(state: &State, id: i64) -> anyhow::Result<bool> {
    state
        .db
        .call(move |conn| {
            conn.query_row(
                "SELECT EXISTS (SELECT 1 FROM users WHERE role = 'admin' AND disabled = 0 AND id != ?1)",
                [id],
                |r| r.get(0),
            )
        })
        .await
}

pub async fn update_user(
    AxumState(state): AxumState<State>,
    Path(id): Path<i64>,
    Json(change): Json<UserChange>,
) -> ApiResult<()> {
    if (change.admin == Some(false) || change.disabled == Some(true)) && !other_admin(&state, id).await? {
        return Err(LAST_ADMIN);
    }
    let hash = match change.password {
        Some(password) => {
            valid_password(&password)?;
            Some(hash_password(password).await?)
        }
        None => None,
    };
    let role = change.admin.map(|admin| if admin { "admin" } else { "user" });
    // A new password or a disabled account ends that user's sessions.
    let sign_out = hash.is_some() || change.disabled == Some(true);
    let updated = state
        .db
        .call(move |conn| {
            let tx = conn.transaction()?;
            let updated = tx.execute(
                "UPDATE users SET password_hash = COALESCE(?1, password_hash), role = COALESCE(?2, role),
                                  disabled = COALESCE(?3, disabled) WHERE id = ?4",
                (hash, role, change.disabled, id),
            )?;
            if sign_out {
                tx.execute("DELETE FROM sessions WHERE user_id = ?1", [id])?;
            }
            tx.commit()?;
            Ok(updated)
        })
        .await?;
    if updated == 0 {
        return Err(AppError::NotFound);
    }
    Ok(())
}

pub async fn delete_user(
    AxumState(state): AxumState<State>,
    Extension(me): Extension<User>,
    Path(id): Path<i64>,
) -> ApiResult<()> {
    if id == me.id {
        return Err(AppError::Conflict("you cannot delete your own account"));
    }
    if !other_admin(&state, id).await? {
        return Err(LAST_ADMIN);
    }
    let deleted = state
        .db
        .call(move |conn| conn.execute("DELETE FROM users WHERE id = ?1", [id]))
        .await?;
    if deleted == 0 {
        return Err(AppError::NotFound);
    }
    Ok(())
}

/// Keys are write-only: the app only learns whether one is saved.
pub async fn settings(AxumState(state): AxumState<State>) -> Json<Value> {
    let s = state.settings();
    Json(json!({
        "radarrUrl": s.radarr_url,
        "radarrKeySet": !s.radarr_key.is_empty(),
        "sonarrUrl": s.sonarr_url,
        "sonarrKeySet": !s.sonarr_key.is_empty(),
        "tmdbKeySet": !s.tmdb_key.is_empty(),
        "pathFrom": s.path_from,
        "pathTo": s.path_to,
    }))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsChange {
    radarr_url: String,
    /// Absent keeps the saved key; an empty string removes it.
    radarr_key: Option<String>,
    sonarr_url: String,
    sonarr_key: Option<String>,
    tmdb_key: Option<String>,
    path_from: String,
    path_to: String,
}

pub async fn save_settings(AxumState(state): AxumState<State>, Json(change): Json<SettingsChange>) -> ApiResult<()> {
    let address = |raw: &str| {
        let url = raw.trim().trim_end_matches('/').to_owned();
        let valid = url.is_empty() || url.starts_with("http://") || url.starts_with("https://");
        valid
            .then_some(url)
            .ok_or(AppError::BadRequest("an address starts with http:// or https://"))
    };
    let (radarr_url, sonarr_url) = (address(&change.radarr_url)?, address(&change.sonarr_url)?);
    let old = state.settings();
    let new = Settings {
        radarr_url,
        sonarr_url,
        sonarr_key: change.sonarr_key.map_or(old.sonarr_key, |k| k.trim().to_owned()),
        radarr_key: change.radarr_key.map_or(old.radarr_key, |k| k.trim().to_owned()),
        tmdb_key: change.tmdb_key.map_or(old.tmdb_key.clone(), |k| k.trim().to_owned()),
        path_from: change.path_from.trim().to_owned(),
        path_to: change.path_to.trim().to_owned(),
    };
    let new_tmdb_key = new.tmdb_key != old.tmdb_key;
    let saved = new.clone();
    state
        .db
        .call(move |conn| {
            saved.save(conn)?;
            if new_tmdb_key {
                // Films without a logo get another look with the new key.
                conn.execute("UPDATE movies SET logo_synced = 0 WHERE logo_url IS NULL", [])?;
            }
            Ok(())
        })
        .await?;
    state.set_settings(new);
    state.sync_now.notify_one();
    Ok(())
}

pub async fn sync(AxumState(state): AxumState<State>) {
    state.sync_now.notify_one();
}
