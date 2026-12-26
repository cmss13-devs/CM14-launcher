//! Wizden credentials never enter CM storage, the hub, or a server's /info request.
use chrono::{DateTime, Utc};
use reqwest::{Client, StatusCode};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::HashMap;
use tokio::sync::Mutex;
use uuid::Uuid;

use super::{http_client, require_browser};
use crate::error::{CommandError, CommandResult};

pub(super) const ISSUER: &str = "https://auth.spacestation14.com/";
static SESSIONS: std::sync::LazyLock<Mutex<HashMap<Uuid, Session>>> =
    std::sync::LazyLock::new(|| Mutex::new(HashMap::new()));

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Session {
    pub user_id: Uuid,
    #[serde(alias = "userName")]
    pub username: String,
    pub token: String,
    expire_time: DateTime<Utc>,
    #[serde(default)]
    remembered: bool,
}

#[derive(Serialize, specta::Type)]
pub struct WizdenAccount {
    id: String,
    name: String,
    remembered: bool,
}

impl Session {
    pub fn account(&self) -> WizdenAccount {
        WizdenAccount {
            id: self.user_id.to_string(),
            name: self.username.clone(),
            remembered: self.remembered,
        }
    }

    fn check(&self, id: Uuid) -> CommandResult<()> {
        if self.user_id != id
            || id.is_nil()
            || self.token.is_empty()
            || self.expire_time <= Utc::now()
        {
            return Err(CommandError::TokenExpired);
        }
        if !valid_name(&self.username) {
            return Err(invalid_response());
        }
        Ok(())
    }
}

fn valid_name(name: &str) -> bool {
    (1..=32).contains(&name.len()) && name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
}

fn invalid_response() -> CommandError {
    CommandError::InvalidResponse("Wizden returned an invalid account".into())
}

fn vault_error(_: keyring::Error) -> CommandError {
    CommandError::Io("Cannot access the system keyring. Try signing in without Remember me.".into())
}

// Secret Service can block on Linux. Keep keyring access off the async executor.
async fn vault<T: Send + 'static>(
    id: Uuid,
    f: impl FnOnce(keyring::Entry) -> CommandResult<T> + Send + 'static,
) -> CommandResult<T> {
    tauri::async_runtime::spawn_blocking(move || {
        let entry = keyring::Entry::new(
            crate::config::get_config().app_identifier,
            &format!("wizden-{id}"),
        )
        .map_err(vault_error)?;
        f(entry)
    })
    .await
    .map_err(|_| CommandError::Io("Account store unavailable".into()))?
}

async fn read(id: Uuid) -> CommandResult<Session> {
    vault(id, move |entry| {
        let encoded = entry.get_password().map_err(|e| match e {
            keyring::Error::NoEntry => CommandError::NotAuthenticated,
            other => vault_error(other),
        })?;
        let result: Session = serde_json::from_str(&encoded).map_err(|_| invalid_response())?;
        if result.user_id != id || !result.remembered {
            return Err(invalid_response());
        }
        Ok(result)
    })
    .await
}

async fn save(session: &Session) -> CommandResult<()> {
    if session.remembered {
        let value = serde_json::to_string(session).map_err(|_| invalid_response())?;
        vault(session.user_id, move |entry| {
            entry.set_password(&value).map_err(vault_error)
        })
        .await?;
    }
    Ok(())
}

async fn forget(id: Uuid) -> CommandResult<()> {
    vault(id, |entry| match entry.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(e) => Err(vault_error(e)),
    })
    .await
}

fn parse_id(value: &str) -> CommandResult<Uuid> {
    Uuid::try_parse(value)
        .ok()
        .filter(|id| !id.is_nil())
        .ok_or(CommandError::NotAuthenticated)
}

#[tauri::command]
#[specta::specta]
pub async fn wizden_accounts(ids: Vec<String>) -> CommandResult<Vec<WizdenAccount>> {
    require_browser()?;
    let mut sessions = SESSIONS.lock().await;
    for id in ids.iter().take(32).filter_map(|s| parse_id(s).ok()) {
        if let std::collections::hash_map::Entry::Vacant(entry) = sessions.entry(id) {
            match read(id).await {
                Ok(login) => {
                    entry.insert(login);
                }
                Err(CommandError::NotAuthenticated) => (),
                Err(error) => return Err(error),
            }
        }
    }
    let mut result: Vec<_> = sessions.values().map(Session::account).collect();
    result.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(result)
}

#[derive(Deserialize)]
struct Denied {
    code: serde_json::Value,
}

fn denied(code: &serde_json::Value) -> CommandError {
    match code.as_str().unwrap_or_default() {
        "TfaRequired" | "TfaInvalid" | "tfaRequired" | "tfaInvalid" => CommandError::Requires2fa,
        "AccountLocked" | "accountLocked" => CommandError::AccountLocked,
        "AccountUnconfirmed" | "accountUnconfirmed" => {
            CommandError::InvalidInput("Confirm your SS14 email first.".into())
        }
        _ => match code.as_i64() {
            Some(3 | 4) => CommandError::Requires2fa,
            Some(5) => CommandError::AccountLocked,
            _ => CommandError::InvalidCredentials,
        },
    }
}

async fn authenticate(
    http: &Client,
    issuer: &str,
    username: &str,
    password: &str,
    code: Option<String>,
) -> CommandResult<Session> {
    let response = http
        .post(format!("{issuer}api/auth/authenticate"))
        .json(&json!({"username": username, "userId": null, "password": password, "tfaCode": code}))
        .send()
        .await?;
    if response.status() == StatusCode::UNAUTHORIZED {
        let reason: Denied = response
            .json()
            .await
            .map_err(|_| CommandError::InvalidCredentials)?;
        return Err(denied(&reason.code));
    }
    if !response.status().is_success() {
        return Err(CommandError::Network(format!(
            "Wizden sign-in failed ({})",
            response.status()
        )));
    }
    let session: Session = response.json().await.map_err(|_| invalid_response())?;
    session.check(session.user_id)?;
    Ok(session)
}

#[tauri::command]
#[specta::specta]
pub async fn wizden_login(
    username: String,
    password: String,
    code: Option<String>,
    remember: bool,
) -> CommandResult<WizdenAccount> {
    require_browser()?;
    if username.trim().is_empty() || password.is_empty() {
        return Err(CommandError::InvalidCredentials);
    }
    let http = http_client()?;
    let mut session = authenticate(&http, ISSUER, username.trim(), &password, code).await?;
    drop(password);
    let mut sessions = SESSIONS.lock().await;
    session.remembered = remember;
    if !remember
        && sessions
            .get(&session.user_id)
            .is_some_and(|old| old.remembered)
    {
        forget(session.user_id).await?;
    }
    if let Err(error) = save(&session).await {
        let _ = revoke(&http, &session).await;
        return Err(error);
    }
    let account = session.account();
    sessions.insert(session.user_id, session);
    Ok(account)
}

async fn revoke(http: &Client, session: &Session) -> CommandResult<()> {
    let response = http
        .post(format!("{ISSUER}api/auth/logout"))
        .json(&json!({"token": session.token}))
        .send()
        .await?;
    if !response.status().is_success() && response.status() != StatusCode::UNAUTHORIZED {
        return Err(CommandError::Network(
            "Wizden could not revoke this session".into(),
        ));
    }
    Ok(())
}

#[tauri::command]
#[specta::specta]
pub async fn wizden_logout(id: String) -> CommandResult<bool> {
    require_browser()?;
    let id = parse_id(&id)?;
    let mut sessions = SESSIONS.lock().await;
    let old = sessions.get(&id).ok_or(CommandError::NotAuthenticated)?;
    if old.remembered {
        forget(id).await?;
    }
    let old = sessions.remove(&id).ok_or(CommandError::NotAuthenticated)?;
    drop(sessions);
    Ok(revoke(&http_client()?, &old).await.is_ok())
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Refreshed {
    new_token: String,
    expire_time: DateTime<Utc>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Profile {
    user_name: String,
    user_id: Uuid,
}

async fn renew(http: &Client, issuer: &str, session: &mut Session) -> CommandResult<()> {
    let refresh = session.expire_time <= Utc::now() + chrono::Duration::days(15);
    let response = if refresh {
        http.post(format!("{issuer}api/auth/refresh"))
            .json(&json!({"token": session.token}))
    } else {
        http.get(format!("{issuer}api/auth/ping"))
            .header("Authorization", format!("SS14Auth {}", session.token))
    }
    .send()
    .await?;
    match response.status() {
        StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => return Err(CommandError::TokenExpired),
        status if !status.is_success() => {
            return Err(CommandError::Network(format!(
                "Wizden session check failed ({status})"
            )))
        }
        _ => (),
    }
    if refresh {
        let new: Refreshed = response.json().await.map_err(|_| invalid_response())?;
        session.token = new.new_token;
        session.expire_time = new.expire_time;
        session.check(session.user_id)?;
    }
    Ok(())
}

#[tauri::command]
#[specta::specta]
pub async fn wizden_refresh(id: String) -> CommandResult<WizdenAccount> {
    require_browser()?;
    Ok(selected(&id).await?.account())
}

// Serialize refreshes so two joins cannot consume the same rotating session.
pub(super) async fn selected(id: &str) -> CommandResult<Session> {
    let id = parse_id(id)?;
    let mut sessions = SESSIONS.lock().await;
    let session = sessions
        .get_mut(&id)
        .ok_or(CommandError::NotAuthenticated)?;
    session.check(id)?;
    let http = http_client()?;
    let old_expiry = session.expire_time;
    renew(&http, ISSUER, session).await?;
    if session.expire_time != old_expiry {
        save(session).await?;
    }
    // Names are display data only. A transient profile outage must not block a
    // verified session or cause us to substitute another account.
    if let Ok(response) = http
        .get(format!("{ISSUER}api/query/userid"))
        .timeout(std::time::Duration::from_secs(5))
        .query(&[("userid", id)])
        .send()
        .await
    {
        if !response.status().is_success() {
            return Ok(session.clone());
        }
        if let Ok(profile) = response.json::<Profile>().await {
            if profile.user_id == id
                && valid_name(&profile.user_name)
                && profile.user_name != session.username
            {
                session.username = profile.user_name;
                save(session).await?;
            }
        }
    }
    Ok(session.clone())
}

#[cfg(test)]
mod tests {
    use super::*;
    const ID: &str = "fe0aae39-64b4-4208-abbd-28f4d782c905";

    #[tokio::test]
    async fn wizden_login_uses_two_factor_and_rotates_without_leaking_the_password() {
        let server = tiny_http::Server::http("127.0.0.1:0").unwrap();
        let issuer = format!("http://{}/", server.server_addr());
        let handler = std::thread::spawn(move || {
            for step in 0..4 {
                let mut request = server
                    .recv_timeout(std::time::Duration::from_secs(10))
                    .unwrap()
                    .unwrap();
                let mut body = String::new();
                request.as_reader().read_to_string(&mut body).unwrap();
                let auth = request
                    .headers()
                    .iter()
                    .find(|h| h.field.equiv("Authorization"));
                let (status, response) = match step {
                    0 | 1 => {
                        assert_eq!(request.url(), "/api/auth/authenticate");
                        assert!(auth.is_none());
                        let data: serde_json::Value = serde_json::from_str(&body).unwrap();
                        assert_eq!(data["username"], "Tester");
                        assert_eq!(data["password"], "synthetic");
                        if step == 0 {
                            assert!(data["tfaCode"].is_null());
                            (401, json!({"code":"TfaRequired","errors":[]}))
                        } else {
                            assert_eq!(data["tfaCode"], "000000");
                            (
                                200,
                                json!({"username":"Tester","userId":ID,"token":"first","expireTime":Utc::now()+chrono::Duration::hours(1)}),
                            )
                        }
                    }
                    2 => {
                        assert_eq!(request.url(), "/api/auth/refresh");
                        assert_eq!(
                            serde_json::from_str::<serde_json::Value>(&body).unwrap(),
                            json!({"token":"first"})
                        );
                        (
                            200,
                            json!({"newToken":"second","expireTime":Utc::now()+chrono::Duration::days(30)}),
                        )
                    }
                    _ => {
                        assert_eq!(request.url(), "/api/auth/ping");
                        assert_eq!(auth.unwrap().value.as_str(), "SS14Auth second");
                        assert!(body.is_empty());
                        (200, json!({}))
                    }
                };
                request
                    .respond(
                        tiny_http::Response::from_string(response.to_string())
                            .with_status_code(status),
                    )
                    .unwrap();
            }
        });
        let client = http_client().unwrap();
        assert!(matches!(
            authenticate(&client, &issuer, "Tester", "synthetic", None).await,
            Err(CommandError::Requires2fa)
        ));
        let mut login = authenticate(
            &client,
            &issuer,
            "Tester",
            "synthetic",
            Some("000000".into()),
        )
        .await
        .unwrap();
        renew(&client, &issuer, &mut login).await.unwrap();
        renew(&client, &issuer, &mut login).await.unwrap();
        assert_eq!(login.token, "second");
        assert_eq!(
            serde_json::to_value(login.account()).unwrap(),
            json!({"id":ID,"name":"Tester","remembered":false})
        );
        assert!(login.check(Uuid::new_v4()).is_err());
        login.expire_time = Utc::now() - chrono::Duration::seconds(1);
        assert!(login.check(login.user_id).is_err());
        handler.join().unwrap();
    }

    #[test]
    fn recognizes_login_failures() {
        assert!(matches!(
            denied(&json!("TfaInvalid")),
            CommandError::Requires2fa
        ));
        assert!(matches!(denied(&json!(3)), CommandError::Requires2fa));
        assert!(matches!(
            denied(&json!("AccountLocked")),
            CommandError::AccountLocked
        ));
        assert!(matches!(
            denied(&json!("InvalidCredentials")),
            CommandError::InvalidCredentials
        ));
    }
}
