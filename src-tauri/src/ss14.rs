//! Only build-time configuration can select the server, broker and bundled client.
//! The webview can request a launch, but never supplies paths, addresses or credentials.
use std::{path::PathBuf, process::Command, time::Duration};

use base64::{engine::general_purpose::STANDARD, Engine};
use reqwest::{header::AUTHORIZATION, Client, StatusCode};
use serde::Deserialize;
use url::Url;
use uuid::Uuid;

use crate::{
    auth::access::{resolve_access_method, AccessMethod},
    byond::ConnectionResult,
    error::{CommandError, CommandResult},
};

const SERVER: Option<&str> = option_env!("CM14_SS14_URL");
const CLIENT: &str = if cfg!(windows) {
    "Content.Client.exe"
} else {
    "Content.Client"
};

pub fn enabled() -> bool {
    cfg!(feature = "cm_ss13") && SERVER.is_some_and(|s| !s.is_empty())
}

fn https_base(value: &str) -> CommandResult<Url> {
    let mut url = Url::parse(value).map_err(|_| invalid_config())?;
    if url.scheme() != "https"
        || url.host().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return Err(invalid_config());
    }
    if !url.path().ends_with('/') {
        url.set_path(&format!("{}/", url.path()));
    }
    Ok(url)
}

fn wizden_address(server: &Url) -> String {
    format!("ss14s://{}", &server[url::Position::BeforeHost..])
}

fn invalid_config() -> CommandError {
    CommandError::NotConfigured {
        feature: "CM14 server".into(),
    }
}

#[derive(Deserialize)]
struct ServerInfo {
    connect_address: Option<String>,
    auth: ServerAuth,
}

#[derive(Deserialize)]
struct ServerAuth {
    mode: String,
    public_key: Option<String>,
}

struct Target {
    udp: String,
    public_key: String,
}

fn target(server: &Url, info: ServerInfo) -> CommandResult<Target> {
    let invalid = || CommandError::InvalidResponse("Invalid CM14 server information".into());
    let public_key = info.auth.public_key.ok_or_else(invalid)?;
    if !matches!(info.auth.mode.as_str(), "Required" | "Optional")
        || STANDARD.decode(&public_key).map_err(|_| invalid())?.len() != 32
    {
        return Err(invalid());
    }
    let udp = match info.connect_address.as_deref() {
        None | Some("") => format!(
            "udp://{}:{}",
            server.host().ok_or_else(invalid)?,
            server.port_or_known_default().ok_or_else(invalid)?
        ),
        Some(address) => {
            let url = Url::parse(address).map_err(|_| invalid())?;
            if url.scheme() != "udp"
                || url.host().is_none()
                || !url.username().is_empty()
                || url.password().is_some()
                || url.query().is_some()
                || url.fragment().is_some()
                || !matches!(url.path(), "" | "/")
                || url.port() == Some(0)
            {
                return Err(invalid());
            }
            url.to_string()
        }
    };
    Ok(Target { udp, public_key })
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Launch {
    user_id: String,
    user_name: String,
    ticket: String,
}

fn credential(method: AccessMethod) -> CommandResult<String> {
    match method {
        AccessMethod::SessionToken { variant, token }
            if variant == "cm_ss13" && !token.is_empty() =>
        {
            Ok(token)
        }
        AccessMethod::Steam(token) if !token.is_empty() => Ok(format!("steam:{token}")),
        _ => Err(CommandError::NotAuthenticated),
    }
}

fn http_client() -> reqwest::Result<Client> {
    Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(15))
        .build()
}

async fn exchange(
    http: &Client,
    broker: &Url,
    method: AccessMethod,
    create_cm: bool,
) -> CommandResult<Launch> {
    let response = http
        .post(
            broker
                .join(if create_cm {
                    "api/launch?create_cm=true"
                } else {
                    "api/launch"
                })
                .map_err(|_| invalid_config())?,
        )
        .header(AUTHORIZATION, format!("SS14Auth {}", credential(method)?))
        .send()
        .await?;
    match response.status() {
        StatusCode::OK => response
            .json()
            .await
            .map_err(|_| CommandError::InvalidResponse("Invalid CM14 login response".into())),
        StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => Err(CommandError::TokenExpired),
        StatusCode::PRECONDITION_REQUIRED => Err(CommandError::Ss14LinkRequired),
        StatusCode::LOCKED => Err(CommandError::InvalidResponse("CM14 history needs review. Contact staff to migrate your existing progress before playing through CM.".into())),
        StatusCode::GONE => Err(CommandError::InvalidResponse("Reconnect your original Space Station 14 account in CM account settings.".into())),
        StatusCode::CONFLICT => Err(CommandError::InvalidResponse(
            "Conflicting account links. Contact CM14 staff before continuing.".into(),
        )),
        status => Err(CommandError::Network(format!(
            "CM14 login failed ({status})"
        ))),
    }
}

fn game_command(
    path: PathBuf,
    address: &str,
    broker: &Url,
    target: Target,
    launch: Launch,
) -> CommandResult<Command> {
    let invalid = || CommandError::InvalidResponse("Invalid CM14 identity or ticket".into());
    let user_id = Uuid::try_parse(&launch.user_id).map_err(|_| invalid())?;
    if user_id.is_nil()
        || !(3..=32).contains(&launch.user_name.len())
        || !launch
            .user_name
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'_')
        || !launch
            .ticket
            .strip_prefix("cm14_")
            .is_some_and(|t| t.len() == 64 && t.bytes().all(|c| c.is_ascii_hexdigit()))
    {
        return Err(invalid());
    }
    let mut cmd = Command::new(&path);
    cmd.current_dir(path.parent().ok_or_else(invalid_config)?)
        .args([
            "--launcher",
            "--connect",
            "--connect-address",
            &target.udp,
            "--ss14-address",
            address,
            "--username",
            &launch.user_name,
        ])
        .env("ROBUST_AUTH_SERVER", broker.as_str())
        .env("ROBUST_AUTH_USERID", user_id.to_string())
        .env("ROBUST_AUTH_PUBKEY", target.public_key)
        .env("ROBUST_AUTH_TOKEN", launch.ticket);
    Ok(cmd)
}

fn spawn_game(cmd: &mut Command) -> CommandResult<()> {
    let mut child = cmd.spawn()?;
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

#[cfg(feature = "steam")]
fn wizden_command(root: &std::path::Path, address: &str) -> Option<Command> {
    if !root.is_absolute() {
        return None;
    }
    // The Windows bootstrapper drops command-line arguments. Start the same
    // launcher it selects and use the bundled .NET runtime.
    let arch = if cfg!(target_arch = "aarch64") && root.join("dotnet_arm64").is_dir() {
        "arm64"
    } else {
        "x64"
    };
    let dir = root.join(format!("bin_{arch}"));
    let exe = dir.join(if cfg!(windows) {
        "SS14.Launcher.exe"
    } else {
        "SS14.Launcher"
    });
    if !exe.is_file() {
        return None;
    }
    let mut cmd = Command::new(exe);
    cmd.current_dir(root)
        .arg(address)
        .env("DOTNET_ROOT", root.join(format!("dotnet_{arch}")));
    for key in [
        "ROBUST_AUTH_SERVER",
        "ROBUST_AUTH_USERID",
        "ROBUST_AUTH_PUBKEY",
        "ROBUST_AUTH_TOKEN",
    ] {
        cmd.env_remove(key);
    }
    Some(cmd)
}

fn open_wizden(_app: &tauri::AppHandle, address: &str) -> CommandResult<()> {
    #[cfg(feature = "steam")]
    {
        use tauri::Manager;
        if let Some(steam) = _app.try_state::<std::sync::Arc<crate::steam::SteamState>>() {
            let apps = steam.client().apps();
            let ss14 = steamworks::AppId(1482520); // Space Station 14 Playtest
            if apps.is_app_installed(ss14) {
                let root = PathBuf::from(apps.app_install_dir(ss14));
                if let Some(mut cmd) = wizden_command(&root, address) {
                    return spawn_game(&mut cmd);
                }
            }
        }
    }
    crate::open_url::open(address)
}

#[tauri::command]
#[specta::specta]
pub async fn launch_ss14(
    app: tauri::AppHandle,
    wizden: bool,
    create_cm: bool,
) -> CommandResult<ConnectionResult> {
    if !enabled() {
        return Err(invalid_config());
    }
    let server = https_base(SERVER.ok_or_else(invalid_config)?)?;
    let address = wizden_address(&server);
    let success = ConnectionResult {
        success: true,
        message: String::new(),
        auth_error: None,
    };
    if wizden {
        // Wizden handles its own sign-in and downloads. Never exchange a CM credential here.
        open_wizden(&app, &address)?;
        return Ok(success);
    }

    let path = std::env::current_exe()?.with_file_name("cm14").join(CLIENT);
    if !path.is_file() {
        return Err(CommandError::NotFound(
            "CM14 client missing. Verify the Steam install or open with Wizden.".into(),
        ));
    }
    let broker = https_base(
        option_env!("CM14_AUTH_URL")
            .filter(|s| !s.is_empty())
            .unwrap_or("https://db.cm-ss13.com/api/ss14auth/"),
    )?;
    let http = http_client()?;
    let info = http
        .get(server.join("info").map_err(|_| invalid_config())?)
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;
    let target = target(&server, info)?;
    let method = match resolve_access_method(&app, &[], None).await {
        Ok(method) => method,
        Err(error) => {
            return Ok(ConnectionResult {
                success: false,
                message: String::new(),
                auth_error: Some(error),
            })
        }
    };
    let launch = exchange(&http, &broker, method, create_cm).await?;
    spawn_game(&mut game_command(path, &address, &broker, target, launch)?)?;
    Ok(success)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn info(address: &str) -> ServerInfo {
        ServerInfo {
            auth: ServerAuth {
                mode: "Required".into(),
                public_key: Some(STANDARD.encode([42; 32])),
            },
            connect_address: Some(address.into()),
        }
    }

    #[test]
    fn destinations_are_separate() {
        let server = https_base("https://example.org:1213/cm14").unwrap();
        assert_eq!(
            server.join("info").unwrap().as_str(),
            "https://example.org:1213/cm14/info"
        );
        assert_eq!(wizden_address(&server), "ss14s://example.org:1213/cm14/");
        assert_eq!(
            target(&server, info("")).unwrap().udp,
            "udp://example.org:1213"
        );
        assert_eq!(
            target(&server, info("udp://game.example.org:1214"))
                .unwrap()
                .udp,
            "udp://game.example.org:1214"
        );
        assert!(target(&server, info("https://example.org/")).is_err());
        let mut invalid = info("");
        invalid.auth.public_key = None;
        assert!(target(&server, invalid).is_err());
        for value in [
            "http://example.org",
            "https://test@example.org",
            "https://example.org/?token=x",
        ] {
            assert!(https_base(value).is_err());
        }
    }

    #[cfg(feature = "steam")]
    #[test]
    fn steam_wizden_receives_only_the_address() {
        let root = std::env::temp_dir().join(Uuid::new_v4().to_string());
        let bin = root.join("bin_x64");
        std::fs::create_dir_all(&bin).unwrap();
        let file = bin.join(if cfg!(windows) {
            "SS14.Launcher.exe"
        } else {
            "SS14.Launcher"
        });
        std::fs::write(&file, []).unwrap();
        let cmd = wizden_command(&root, "ss14s://example.org/").unwrap();
        std::fs::remove_file(file).unwrap();
        std::fs::remove_dir(bin).unwrap();
        std::fs::remove_dir(root).unwrap();
        assert_eq!(cmd.get_args().collect::<Vec<_>>(), ["ss14s://example.org/"]);
        assert!(cmd
            .get_envs()
            .all(|(name, value)| name == "DOTNET_ROOT" || value.is_none()));
    }

    #[test]
    fn only_cm_credentials_can_be_exchanged() {
        assert!(credential(AccessMethod::Byond).is_err());
        assert!(credential(AccessMethod::None).is_err());
        assert!(credential(AccessMethod::HubTicket("test".into())).is_err());
        assert!(credential(AccessMethod::SessionToken {
            variant: "ss13".into(),
            token: "test".into()
        })
        .is_err());
        assert_eq!(
            credential(AccessMethod::SessionToken {
                variant: "cm_ss13".into(),
                token: "test".into()
            })
            .unwrap(),
            "test"
        );
        assert_eq!(
            credential(AccessMethod::Steam("test".into())).unwrap(),
            "steam:test"
        );
    }

    #[tokio::test]
    async fn exchanges_cm_credentials_for_a_ticket_without_following_redirects() {
        let server = tiny_http::Server::http("127.0.0.1:0").unwrap();
        let base = Url::parse(&format!("http://{}/api/ss14auth/", server.server_addr())).unwrap();
        let handler = std::thread::spawn(move || {
            for (auth, status) in [
                ("SS14Auth steam:example", 200),
                ("SS14Auth oidc", 428),
                ("SS14Auth oidc", 200),
                ("SS14Auth oidc", 423),
                ("SS14Auth oidc", 410),
                ("SS14Auth oidc", 409),
                ("SS14Auth oidc", 302),
            ] {
                let req = server
                    .recv_timeout(Duration::from_secs(5))
                    .unwrap()
                    .unwrap();
                assert_eq!(req.method(), &tiny_http::Method::Post);
                let expected = if auth == "SS14Auth oidc" && status == 200 {
                    "/api/ss14auth/api/launch?create_cm=true"
                } else {
                    "/api/ss14auth/api/launch"
                };
                assert_eq!(req.url(), expected);
                assert!(req
                    .headers()
                    .iter()
                    .any(|h| h.field.equiv("Authorization") && h.value.as_str() == auth));
                let response = tiny_http::Response::from_string(r#"{"userId":"74a82703-832a-4bd9-9bf7-b0281740a885","userName":"Marine","ticket":"test"}"#)
                    .with_status_code(status)
                    .with_header(tiny_http::Header::from_bytes("Location","/redirect").unwrap());
                req.respond(response).unwrap();
            }
        });
        let http = http_client().unwrap();
        let response = exchange(&http, &base, AccessMethod::Steam("example".into()), false)
            .await
            .unwrap();
        assert_eq!(response.user_name, "Marine");
        let oidc = || AccessMethod::SessionToken {
            variant: "cm_ss13".into(),
            token: "oidc".into(),
        };
        assert!(matches!(
            exchange(&http, &base, oidc(), false).await,
            Err(CommandError::Ss14LinkRequired)
        ));
        assert!(exchange(&http, &base, oidc(), true).await.is_ok());
        for expected in ["migrate", "Reconnect", "account"] {
            assert!(matches!(
                exchange(&http, &base, oidc(), false).await,
                Err(CommandError::InvalidResponse(reason)) if reason.to_ascii_lowercase().contains(&expected.to_ascii_lowercase())
            ));
        }
        assert!(
            matches!(exchange(&http,&base,oidc(),false).await,Err(CommandError::Network(reason)) if reason.contains("302"))
        );
        handler.join().unwrap();
    }

    #[test]
    fn ticket_is_passed_only_to_game_environment() {
        let broker = https_base("https://db.example.org/api/ss14auth").unwrap();
        let server = https_base("https://example.org").unwrap();
        let ticket = format!("cm14_{}", "a".repeat(64));
        let build = |token: &str| {
            game_command(
                PathBuf::from("cm14").join(CLIENT),
                &wizden_address(&server),
                &broker,
                target(&server, info("")).unwrap(),
                Launch {
                    user_id: "74a82703-832a-4bd9-9bf7-b0281740a885".into(),
                    user_name: "Marine".into(),
                    ticket: token.into(),
                },
            )
        };
        assert!(build("account-token").is_err());
        let cmd = build(&ticket).unwrap();
        let args: Vec<_> = cmd.get_args().map(|a| a.to_str().unwrap()).collect();
        assert_eq!(
            args,
            [
                "--launcher",
                "--connect",
                "--connect-address",
                "udp://example.org:443",
                "--ss14-address",
                "ss14s://example.org/",
                "--username",
                "Marine"
            ]
        );
        let env: std::collections::HashMap<_, _> = cmd
            .get_envs()
            .map(|(k, v)| (k.to_str().unwrap(), v.unwrap().to_str().unwrap()))
            .collect();
        assert_eq!(env["ROBUST_AUTH_TOKEN"], ticket);
        assert_eq!(
            env["ROBUST_AUTH_SERVER"],
            "https://db.example.org/api/ss14auth/"
        );
        assert_eq!(
            env["ROBUST_AUTH_USERID"],
            "74a82703-832a-4bd9-9bf7-b0281740a885"
        );
        assert_eq!(env["ROBUST_AUTH_PUBKEY"], STANDARD.encode([42; 32]));
    }
}
