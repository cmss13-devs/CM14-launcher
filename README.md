> [!IMPORTANT]
> Install directly from GitHub Actions here:
>
> <a href="https://github.com/cmss13-devs/launcher/releases/tag/v0.19.6">
>  <img src="https://img.shields.io/badge/Windows-0078D6?style=for-the-badge&logo=windows&logoColor=white" alt="Windows download link"/>
> </a>

# SS13 Launcher ![Steam Build](https://img.shields.io/github/actions/workflow/status/cmss13-devs/cm-launcher/steam.yml?style=for-the-badge&label=STEAM%20BUILD) ![GitHub Build](https://img.shields.io/github/actions/workflow/status/cmss13-devs/cm-launcher/build.yml?style=for-the-badge&label=GITHUB%20BUILD) ![Tests](https://img.shields.io/github/actions/workflow/status/cmss13-devs/cm-launcher/build.yml?style=for-the-badge&label=TESTS)

A launcher for Space Station 13 servers, using [Tauri](https://v2.tauri.app/) and managing BYOND versions internally.

## Screenshots

| CM-SS13 Game Servers                                                                                                                               | Authentication Options (Steam only available in Steam builds)                                                                                      | Automatic Relay Selection                                                                                                                          |
| -------------------------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------- |
| <img width="1992" height="1188" alt="VcnBDvrlqS7Tfryu@2x" src="https://github.com/user-attachments/assets/d8b5ac37-e818-45cb-b020-5fd96dc64f50" /> | <img width="1981" height="1179" alt="0SR6wKmNaPuefRBK@2x" src="https://github.com/user-attachments/assets/e196bac1-f134-42da-9990-4e4864c24129" /> | <img width="1996" height="1200" alt="6whuDKXeRfZD5E3f@2x" src="https://github.com/user-attachments/assets/b4f08132-6740-4b50-bb91-8f527e2aab5f" /> |

## Features

### BYOND

- Automatically installs the correct version for the game server you are connecting to.
- Private WebView2 install location to avoid conflicts with system BYOND.

### Authentication

- CM-SS13 Authentication via web browser authentication flow
  - Handles tokens refresh to stay logged in indefinitely
- BYOND Authentication via pager
- Steam Authentication via Authentication ticket flow/Authentik backend

### Space Station 14 in the CM launcher

Open **SS14** to browse the public Wizden hub, search by name, address or tag,
star servers or direct-connect with `ss14://` and `ss14s://`. You can browse
before signing in. Select **Sign in with Wizden** or join a server to sign in
with your SS14 account and two-factor code. No CM account, CM broker or separate
SS14 launcher installation is required for public servers. Server rules,
allowlists, capacity and privacy policies still apply.

Use **Add account** and the account selector to switch Wizden identities.
**Remember me** stores the session in the OS keyring. Otherwise it stays in
memory until logout or launcher exit. The launcher stores only account IDs and
display preferences in web storage. Signing out removes the local login and
attempts to revoke that session at Wizden. It never imports the Steam Playtest
launcher's sessions. The active account is checked before joining and every
30 minutes while the SS14 tab is open. A name change never selects another UUID.

#### CM14 accounts and progress

The CM14 row offers CM or linked Steam sign-in, Wizden sign-in and the existing
**Open in Wizden** shortcut. The shortcut sends just the address to an installed
launcher. For integrated joins, you can choose the stock SS14 client or a bundled
CM14 client if installed. Only the configured CM14 server can use CM sign-in or
the bundled client. Public and direct joins always use the stock client.

1. Returning players should open **Linked account** and **Open CM account settings**.
   Link the original Space Station 14 account under **Linked Accounts** using the
   same CM account as the launcher.
2. **Check link** reads the broker's verified name and UUID without creating a
   profile. Compare it with the selected Wizden login. Both sign-ins should use
   that UUID. Check any mismatch before joining.
3. **Start a separate CM profile** is offered only after the broker reports no
   verified link. This creates separate progress. If you later link an existing
   CM profile, retry a CM join and contact staff. The broker places the CM login
   on hold and records a 15-minute proof for [staff migration review](https://github.com/cmss13-devs/ColonialMarines14/pull/2898).
   Staff can ask you to retry to renew it. The launcher never merges or overwrites
   characters, playtime or moderation records. If a link was removed, reconnect
   the original account before using CM again.

#### Configuration and packaging

The generic SS13 build disables SS14. CM builds always expose the SS14 browser.
Set these build variables only for the trusted CM14 environment.

| Variable | Purpose |
| --- | --- |
| `CM14_SS14_URL` | HTTPS status base such as `https://games.example.org/cm14/`. Omit to hide just the CM14 row. |
| `CM14_AUTH_URL` | HTTPS [broker](https://github.com/cmss13-devs/cm-api-rs/pull/9) base. Defaults to `https://db.cm-ss13.com/api/ss14auth/`. |
| `CM14_ACCOUNT_URL` | CM account settings. Defaults to `https://db.cm-ss13.com/account`. |

The CM14 server must publish its Wizden-compatible build information and auth
public key in `/info`. Set `connect_address` when UDP uses another host or port.
Use the [proxy](https://github.com/cmss13-devs/MultiAuthProxy/pull/2) and broker
for dual login. Verify that CM OIDC and Steam credentials target the same API.
CM login exchanges a credential for a one-use ticket after stock downloads finish.
The selected game receives its own auth settings via the process environment.

The CM workflow builds the upstream [SS14 launcher and loader](https://github.com/space-wizards/SS14.Launcher/tree/42274cdc7869d6f0f7c87f8c381ec3de776ead2f)
with a headless entry point, a separate `cm14-launcher` data directory and the
upstream verification key. It uses the upstream engine checks, content cache,
server manifests and automatic client zipping. The helper receives the selected
session through a private pipe after policy consent and downloads. Keep the entire
`ss14/` folder including `signing_key` and `SS14-LICENSE.txt`. When updating the
pinned revision, review the transient account substitution, upstream dependency
versions, signing behavior and consent handshake.

For local debugging install Git, Python 3.11+ and the .NET 10 SDK. From the
repository root on Windows run the following commands. On Linux substitute
`linux-x64` and omit `.exe`.

```sh
python scripts/ss14/build.py win-x64 src-tauri/target/debug/ss14
python scripts/ss14/smoke.py src-tauri/target/debug/ss14/SS14.Launcher.exe
python scripts/ss14/test_package.py
```

The Steam workflow optionally includes a standalone CM14 client. Set
`CM14_CLIENT_WINDOWS_URL` and `CM14_CLIENT_WINDOWS_SHA256` or their
`CM14_CLIENT_LINUX_URL` and `CM14_CLIENT_LINUX_SHA256` counterparts. Use a
trusted HTTPS ZIP with `Content.Client.exe` or `Content.Client` at its root,
plus runtime, resources and dependencies. The workflow verifies the pinned SHA-256
and installs into `cm14/`. Update both variables and publish a new depot when this
client changes. Omit both variables to ship only the stock path. A server content
ZIP is insufficient. Before release, verify real CM, Steam and Wizden sign-ins
on the same server and compare UUID, characters and playtime.

### Rich Presence

- Supports Steam and Discord rich presence
- Displays currently launched server, as well as the number of players online
- Allows friends to join directly from the friends list

### CI/CD

- Automatically deploys tagged versions to GitHub Releases and Steam
- Steam releases are pushed to a `latest` branch for manual deployment to `default`.

## Development

### Prerequisites

- [Node.js](https://nodejs.org/) (LTS)
- [Rust](https://rustup.rs/) (stable)
- Platform-specific dependencies (see below)

Install frontend dependencies first:

```bash
npm install
```

### Build Variants

The launcher has two variants controlled by Cargo features and Tauri config overlays:

| Variant | Feature flag | Config overlay | Description |
|---------|-------------|----------------|-------------|
| **SS13 (generic)** | _(none)_ | _(none)_ | Generic SS13 server browser |
| **CM-SS13** | `cm_ss13` | `--config src-tauri/tauri.cm.conf.json` | CM-SS13 specific launcher |

Both variants can optionally include Steam support by adding the `steam` feature.

### Dev Mode (with hot-reloading)

```bash
# SS13 (generic)
npm run tauri -- dev

# CM-SS13
npm run tauri -- dev --features cm_ss13 --config src-tauri/tauri.cm.conf.json

# Either variant with Steam support
npm run tauri -- dev --features steam
npm run tauri -- dev --features cm_ss13,steam --config src-tauri/tauri.cm.conf.json
```

To run a Steam build in development, place a file named `steam_appid.txt` in `src-tauri/` containing `4313790`. Otherwise, the app will immediately close and attempt to reopen via Steam.

### Production Builds

```bash
# SS13 (generic)
npm run tauri -- build

# CM-SS13
npm run tauri -- build --features cm_ss13 --config src-tauri/tauri.cm.conf.json
```

### Windows Setup

Download the WebView2 fixed runtime (bundled into the installer so users don't need system WebView2):

```powershell
./scripts/download-webview2.ps1
```

No other platform-specific setup is needed on Windows.

### Linux Setup

Install system dependencies (Ubuntu 24.04):

```bash
sudo apt-get install -y \
  libwebkit2gtk-4.1-0 libwebkit2gtk-4.1-dev \
  libjavascriptcoregtk-4.1-0 libjavascriptcoregtk-4.1-dev \
  gir1.2-javascriptcoregtk-4.1 gir1.2-webkit2-4.1 \
  libappindicator3-dev librsvg2-dev \
  patchelf musl-tools cabextract
```

Linux builds require bundled sidecars (Wine, WebView2, cabextract) for running BYOND.

1. Download Wine, winetricks, and cabextract (bundles Wine so Linux users can run BYOND via Wine):

   ```bash
   ./scripts/download-wine.sh
   ```

2. Download the WebView2 fixed runtime:

   ```bash
   ./scripts/download-webview2.sh
   ```

3. Prepare the sidecar directory for AppImage bundling. The directory name must match the `productName` in tauri.conf.json:

   ```bash
   # For SS13 (generic) - productName is "SS13 Launcher"
   mkdir -p "/tmp/lib/SS13 Launcher"
   cp src-tauri/wine.tar.zst "/tmp/lib/SS13 Launcher/"
   cp src-tauri/winetricks "/tmp/lib/SS13 Launcher/"
   cp src-tauri/cabextract "/tmp/lib/SS13 Launcher/"
   chmod +x "/tmp/lib/SS13 Launcher/winetricks" "/tmp/lib/SS13 Launcher/cabextract"
   cp -r src-tauri/webview2-runtime "/tmp/lib/SS13 Launcher/webview2-runtime"

   # For CM-SS13 - productName is "CM-SS13 Launcher"
   mkdir -p "/tmp/lib/CM-SS13 Launcher"
   cp src-tauri/wine.tar.zst "/tmp/lib/CM-SS13 Launcher/"
   cp src-tauri/winetricks "/tmp/lib/CM-SS13 Launcher/"
   cp src-tauri/cabextract "/tmp/lib/CM-SS13 Launcher/"
   chmod +x "/tmp/lib/CM-SS13 Launcher/winetricks" "/tmp/lib/CM-SS13 Launcher/cabextract"
   cp -r src-tauri/webview2-runtime "/tmp/lib/CM-SS13 Launcher/webview2-runtime"
   ```

4. Linux AppImage builds also require a custom tauri-cli fork and the linux config overlay:

   ```bash
   cargo install tauri-cli --git https://github.com/tauri-apps/tauri --branch feat/truly-portable-appimage --force
   ```

5. Build with the linux config overlay and the `ADD_DIR` env var:

   ```bash
   # SS13 (generic)
   ADD_DIR="/tmp/lib/SS13 Launcher" cargo tauri build --config src-tauri/tauri.linux.conf.json

   # CM-SS13
   ADD_DIR="/tmp/lib/CM-SS13 Launcher" cargo tauri build --features cm_ss13 \
     --config src-tauri/tauri.cm.conf.json --config src-tauri/tauri.linux.conf.json
   ```

### Regenerating TypeScript Bindings

When Tauri commands or types change, regenerate the TS bindings:

```bash
cd src-tauri && cargo test --features steam --lib export_bindings
```

The `steam` feature is required so that Steam-specific bindings are included.

### To-Do

See issues tagged with https://github.com/cmss13-devs/cm-launcher/labels/feature-request or https://github.com/cmss13-devs/cm-launcher/labels/bug as an easy place to start contributing.
