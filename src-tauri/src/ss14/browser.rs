use serde::{Deserialize, Serialize};
use serde_json::json;
use std::{collections::HashSet, path::PathBuf, process::Stdio, time::Duration};
use tauri::Emitter;
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    process::Command,
    sync::Mutex,
};
use url::Url;

use super::{accounts, http_client, invalid_config, require_browser, CLIENT, SERVER};
use crate::{
    auth::access::AuthError,
    error::{CommandError, CommandResult},
};

const HUB: &str = "https://hub.spacestation14.com/api/servers";
const FALLBACK: &str = "https://hub.fallback.spacestation14.com/api/servers";

pub(super) fn address(value: &str) -> CommandResult<String> {
    let invalid = || CommandError::InvalidInput("Enter an SS14 server address.".into());
    let value = value.trim();
    if value.is_empty()
        || value.len() > 2048
        || value
            .chars()
            .any(|c| c.is_control() || c.is_whitespace() || c == '\\')
    {
        return Err(invalid());
    }
    let fixed = if value.contains("://") {
        value.to_string()
    } else {
        format!("ss14://{value}")
    };
    let url = Url::parse(&fixed).map_err(|_| invalid())?;
    if !matches!(url.scheme(), "ss14" | "ss14s")
        || url.host_str().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
        || url.port() == Some(0)
        || url.host_str().is_some_and(|host| host.contains('%'))
    {
        return Err(invalid());
    }
    Ok(url.to_string())
}

#[derive(Deserialize)]
struct Listing {
    address: String,
    #[serde(rename = "statusData")]
    status: Status,
}

#[derive(Deserialize)]
struct Status {
    name: String,
    #[serde(default)]
    players: u32,
    soft_max_players: Option<u32>,
    tags: Option<Vec<String>>,
}

#[derive(Serialize, specta::Type)]
pub struct Ss14ServerEntry {
    address: String,
    name: String,
    players: u32,
    capacity: Option<u32>,
    tags: Vec<String>,
}

fn parse_hub(rows: Vec<serde_json::Value>) -> Vec<Ss14ServerEntry> {
    let mut seen = HashSet::new();
    rows.into_iter()
        .filter_map(|row| {
            let item: Listing = serde_json::from_value(row).ok()?;
            let address = address(&item.address).ok()?;
            if item.status.name.trim().is_empty() || !seen.insert(address.clone()) {
                return None;
            }
            Some(Ss14ServerEntry {
                address,
                name: item.status.name.chars().take(160).collect(),
                players: item.status.players,
                capacity: item.status.soft_max_players.filter(|n| *n > 0),
                tags: item
                    .status
                    .tags
                    .unwrap_or_default()
                    .into_iter()
                    .filter(|tag| tag.len() <= 48)
                    .take(32)
                    .collect(),
            })
        })
        .collect()
}

#[tauri::command]
#[specta::specta]
pub async fn ss14_servers() -> CommandResult<Vec<Ss14ServerEntry>> {
    require_browser()?;
    let http = http_client()?;
    for url in [HUB, FALLBACK] {
        let Ok(response) = http.get(url).send().await else {
            continue;
        };
        if response.status().is_success() {
            if let Ok(rows) = response.json().await {
                return Ok(parse_hub(rows));
            }
        }
    }
    Err(CommandError::Network(
        "Wizden hub unavailable. Direct connect is still available.".into(),
    ))
}

#[derive(Serialize, specta::Type)]
pub struct Ss14Options {
    cm_address: Option<String>,
    cm_client: bool,
    stock_client: bool,
}

fn bridge() -> CommandResult<PathBuf> {
    let name = if cfg!(windows) {
        "SS14.Launcher.exe"
    } else {
        "SS14.Launcher"
    };
    let path = std::env::current_exe()?;
    let adjacent = path.with_file_name("ss14").join(name);
    #[cfg(target_os = "linux")]
    if !adjacent.is_file() {
        // Steam's unpacked AppImage stores the launcher in bin or shared/bin.
        if let Some(parent) = path.parent().filter(|p| p.ends_with("bin")) {
            let root = parent.parent().ok_or_else(invalid_config)?;
            let root = if root.ends_with("shared") {
                root.parent().ok_or_else(invalid_config)?
            } else {
                root
            };
            let packaged = root.join("ss14").join(name);
            if !packaged.is_file() {
                let sidecar = root.join("lib/SS13 Launcher/ss14").join(name);
                if sidecar.is_file() {
                    return Ok(sidecar);
                }
            }
            return Ok(packaged);
        }
    }
    Ok(adjacent)
}

pub(super) fn cm_client() -> CommandResult<PathBuf> {
    Ok(bridge()?
        .parent()
        .ok_or_else(invalid_config)?
        .with_file_name("cm14")
        .join(CLIENT))
}

#[tauri::command]
#[specta::specta]
pub fn ss14_options() -> CommandResult<Ss14Options> {
    require_browser()?;
    Ok(Ss14Options {
        cm_address: SERVER
            .and_then(|s| super::https_base(s).ok())
            .map(|server| super::wizden_address(&server)),
        cm_client: cm_client()?.is_file(),
        stock_client: bridge()?.is_file(),
    })
}

#[derive(Clone, PartialEq, Serialize, Deserialize, specta::Type)]
pub struct Ss14Policy {
    pub link: String,
    identifier: String,
    version: String,
}

#[derive(Serialize, Default, specta::Type)]
pub struct Ss14Result {
    pub policy: Option<Ss14Policy>,
    pub auth_error: Option<AuthError>,
    pub account: Option<accounts::WizdenAccount>,
}

#[derive(Deserialize)]
struct Message {
    state: String,
    policy: Option<Ss14Policy>,
    code: Option<String>,
}

pub(super) enum Identity {
    Wizden(accounts::Session),
    Cm {
        method: crate::auth::access::AccessMethod,
        create: bool,
    },
}

impl Identity {
    pub async fn resolve(self) -> CommandResult<(super::Launch, Option<accounts::WizdenAccount>)> {
        match self {
            Self::Wizden(session) => {
                let account = session.account();
                Ok((
                    super::Launch {
                        user_id: session.user_id.to_string(),
                        user_name: session.username,
                        ticket: session.token,
                    },
                    Some(account),
                ))
            }
            Self::Cm { method, create } => {
                let launch =
                    super::exchange(&http_client()?, &super::broker()?, method, create).await?;
                super::validate_ticket(&launch)?;
                Ok((launch, None))
            }
        }
    }
}

static JOIN: Mutex<()> = Mutex::const_new(());
static CANCEL: Mutex<Option<tokio::sync::oneshot::Sender<()>>> = Mutex::const_new(None);

#[tauri::command]
#[specta::specta]
pub async fn cancel_ss14() {
    if let Some(sender) = CANCEL.lock().await.take() {
        let _ = sender.send(());
    }
}

pub(super) async fn join(
    app: &tauri::AppHandle,
    address: String,
    identity: Identity,
    accepted: Option<Ss14Policy>,
) -> CommandResult<Ss14Result> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    let operation = "SS14 download".to_string();
    let _join = JOIN.try_lock().map_err(|_| CommandError::Busy {
        operation: operation.clone(),
    })?;
    *CANCEL.lock().await = Some(tx);
    let result = tokio::select! {
        result = run(app,address,identity,accepted) => result,
        () = tokio::time::sleep(Duration::from_secs(1250)) => Err(CommandError::Timeout{operation}),
        _ = rx => Err(CommandError::Cancelled{operation}),
    };
    *CANCEL.lock().await = None;
    result
}

async fn run(
    app: &tauri::AppHandle,
    address: String,
    identity: Identity,
    accepted: Option<Ss14Policy>,
) -> CommandResult<Ss14Result> {
    let path = bridge()?;
    if !path.is_file() {
        return Err(CommandError::NotFound(
            "SS14 updater missing. Verify the CM launcher installation.".into(),
        ));
    }
    let mut command = Command::new(&path);
    command
        .current_dir(path.parent().ok_or_else(invalid_config)?)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    for name in [
        "ROBUST_AUTH_SERVER",
        "ROBUST_AUTH_TOKEN",
        "ROBUST_AUTH_PUBKEY",
        "ROBUST_AUTH_USERID",
        "SS14_LAUNCHER_OVERRIDE_AUTH_URL",
        "SS14_DISABLE_SIGNING",
    ] {
        command.env_remove(name);
    }
    if matches!(identity, Identity::Cm { .. }) {
        command.env("SS14_LAUNCHER_OVERRIDE_AUTH_URL", super::broker()?.as_str());
    }
    let mut child = command.spawn()?;
    let failed = || CommandError::InvalidResponse("The SS14 updater stopped unexpectedly.".into());
    let mut input = child.stdin.take().ok_or_else(failed)?;
    let mut output = BufReader::new(child.stdout.take().ok_or_else(failed)?).lines();
    input
        .write_all(format!("{}\n", json!({"address":address,"accepted":accepted})).as_bytes())
        .await?;
    let mut login = Some(identity);
    let mut result = Ss14Result::default();
    while let Some(line) = output.next_line().await? {
        let message: Message = serde_json::from_str(&line).map_err(|_| failed())?;
        match message.state.as_str() {
            "policy" => {
                let policy = message.policy.ok_or_else(failed)?;
                if !Url::parse(&policy.link).is_ok_and(|url| {
                    matches!(url.scheme(), "https" | "http")
                        && url.has_host()
                        && url.username().is_empty()
                        && url.password().is_none()
                }) {
                    return Err(CommandError::InvalidResponse(
                        "Invalid privacy policy URL.".into(),
                    ));
                }
                result.policy = Some(policy);
                child.wait().await?;
                return Ok(result);
            }
            "updating" => {
                let _ = app.emit("ss14-progress", "updating");
            }
            "starting" => {
                let _ = app.emit("ss14-progress", "starting");
                let (launch, account) = login.take().ok_or_else(failed)?.resolve().await?;
                result.account = account;
                let data = json!({"userId":launch.user_id,"username":launch.user_name,"token":launch.ticket});
                input.write_all(format!("{data}\n").as_bytes()).await?;
                input.shutdown().await?;
            }
            "running" if login.is_none() => {
                let app = app.clone();
                tauri::async_runtime::spawn(async move {
                    let _ = output.next_line().await;
                    if child.wait().await.is_ok_and(|s| !s.success()) {
                        let _ = app.emit("ss14-progress", "failed");
                    }
                });
                return Ok(result);
            }
            "failed" => {
                return Err(CommandError::InvalidResponse(format!(
                    "SS14 connection failed ({})",
                    message.code.unwrap_or_default()
                )))
            }
            _ => return Err(failed()),
        }
    }
    Err(failed())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn client_selection_never_accepts_a_cm_identity_on_public_servers() {
        use super::super::Ss14Route;
        assert!(matches!(
            serde_json::from_value::<Ss14Route>(
                json!({"kind":"cm14","id":null,"create":false,"bundled":true})
            ),
            Ok(Ss14Route::Cm14 { .. })
        ));
        assert!(serde_json::from_value::<Ss14Route>(
            json!({"kind":"server","address":"ss14://other","id":null})
        )
        .is_err());
    }

    #[test]
    fn accepts_stock_routes_only() {
        for (input, expected) in [
            ("station.org:1212", "ss14://station.org:1212"),
            ("ss14s://station.org/path/", "ss14s://station.org/path/"),
            ("ss14://[::1]:1212", "ss14://[::1]:1212"),
        ] {
            assert_eq!(address(input).unwrap(), expected);
        }
        for invalid in [
            "",
            "file:///C:/client",
            "https://hub.example",
            "ss14://host:0",
            "ss14://a@host",
            "ss14://host/?token=x",
            "ss14://host/#id",
            "ss14://station\n--arg",
            "ss14://host\\a",
        ] {
            assert!(address(invalid).is_err(), "{invalid}");
        }
    }

    #[test]
    fn hub_is_public_data_and_bad_rows_are_isolated() {
        let row = json!({"address":"ss14s://station.org/","statusData":{"name":"Server","players":7,"soft_max_players":20,"tags":["en"]}});
        let servers = parse_hub(vec![
            json!({"address":"missing"}),
            row.clone(),
            row,
            json!({"address":"file://bad","statusData":{"name":"Bad"}}),
        ]);
        assert_eq!(servers.len(), 1);
        assert_eq!(servers[0].capacity, Some(20));
        assert_eq!(servers[0].players, 7);
    }

    #[cfg(feature = "cm_ss13")]
    #[tokio::test]
    #[ignore = "live public hub"]
    async fn lists_public_servers_without_login() {
        let servers = ss14_servers().await.unwrap();
        assert!(!servers.is_empty());
        println!("{} public SS14 servers", servers.len());
    }
}
