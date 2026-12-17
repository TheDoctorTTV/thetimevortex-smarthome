# Self-hosted server: plan

Living planning doc. Edit freely as decisions change. Nothing here is built yet.

Status legend: ✅ decided · ❓ open · 💡 suggestion, not yet agreed

---

## 1. Goal

Control smart devices remotely. A server on a Linux host talks to the devices.
Clients talk only to the server, over a private network (Tailscale) or a
reverse proxy. Port forwarding is possible but recommended against.

## 2. Modes ✅

| | Local mode (today) | Server mode |
|---|---|---|
| Who talks to devices | The client itself | The server |
| Where configs and device list live | On the client, and never leave it except by Export | On the server |
| What the client talks to | The devices | Only the server |

```
Local mode:   Client ───────────────────────────► Tuya :6668 / Kasa :9999

Server mode:  Client ──► Server (Tailscale / proxy) ──► Tuya :6668 / Kasa :9999
```

### 2.1 Switching Local → Server ✅
- The local device list is **kept** by default.
- The user can choose to delete it instead.

## 3. Architecture ✅

The server reuses the Rust core and runs headless.

Today only `lib.rs`, `desktop.rs` and `updates.rs` depend on Tauri. The device
code (`tuya.rs`, `kasa.rs`, `scan.rs`, `config.rs`, `logger.rs`) does not.

✅ Split into three parts:

```
core    (no Tauri)  : tuya, kasa, scan, config, logger, transfer
app     (Tauri)     : core + desktop/tray + the 36 Tauri commands
server  (headless)  : core + HTTP API + web dashboard
```

✅ The web dashboard reuses `ui/`. `app.js` calls `invoke(...)` in 46 places.
A small transport layer picks `invoke` (Tauri) or `fetch("/api/...")` (browser).

✅ The dashboard looks like the client: server version in the top-left corner,
an About tab that shows the version and update status.

## 4. Roles and auth ✅

Only two kinds of access:

| Who | How they get in | Privilege |
|---|---|---|
| Admin (exactly one) | Logs in to the web dashboard | Admin |
| Paired client (app) | Paired with PIN / QR, then uses its token | User |

### 4.1 Admin account
- ✅ Single admin, no other dashboard users.
- ✅ Password: minimum 12, maximum 96 characters.
- ✅ Hash with Argon2id.
- ✅ Session cookie: `HttpOnly`, `Secure`, `SameSite`.
- ✅ Strict login rate limiting (stricter than the rest of the API).
- ✅ 2FA (TOTP) and passkeys: later.
- ✅ First-run claim: on first start the server prints a one-time setup code
  to `journalctl` / `docker logs`. Creating the admin requires that code, so
  whoever reaches the page first can't take the server.
- ✅ Admin recovery: a CLI command on the host (for example
  `smarthome-server reset-admin`).
- ✅ Login rate limit: 5 tries, then a lockout that grows with each further
  failure: 1 min → 5 min → 15 min → 60 min.
- ✅ Session lifetime and idle timeout. Two separate clocks:
  - **Idle timeout**: logged out after this long with no activity.
  - **Absolute lifetime**: logged out after this long, even while active.
  - Common for admin panels: idle 30–60 min, absolute 12–24 h.
  - ✅ Idle timeout 30 min, absolute lifetime 6 h.

### 4.2 Breached-password check ✅
- ✅ Online check with the HIBP range API. No bundled list (keeps the server small).
- The server is allowed outbound, so this doesn't touch the client's
  outbound-only rule.
- How it stays private: the server sends only the first 5 characters of the
  password's SHA-1 hash and compares the returned list locally. The password
  and its full hash never leave the server.
- The full HIBP list is far too big to cache (tens of GB), so a full offline
  copy isn't an option.
- ✅ Fallback when HIBP is unreachable: a common-passwords list,
  **downloaded** by the server and cached, refreshed monthly. Not bundled in
  the binary, so it doesn't add bloat.
- ✅ Size: top 100,000 (about 1 MB).
- ✅ Source: SecLists `Passwords/Common-Credentials/Pwdb_top-100000.txt`
  (about 828 KB, one password per line). SecLists is MIT licensed: free to
  use and redistribute, as long as the copyright notice is kept.
  ✅ Include the SecLists MIT copyright notice (for example in a
  third-party licenses file and the About tab).
- ✅ If both fail: allow the password, log it, and show a warning to the
  admin. Passwords are only set at first run and on change, so this is rare.

### 4.3 Client pairing (PIN / QR → token) ✅
Same idea as Export/Import (`transfer.rs`): the 6-digit code is never the key
itself. SPAKE2 turns it into a strong shared key.

```
Admin dashboard            Server                         Client app
     │ "Add client"          │                                │
     │──────────────────────►│ makes 6-digit code + QR        │
     │◄── shows code/QR ─────│ (valid 120 s, 3 wrong tries)   │
     │                       │                                │
     │                       │◄──── SPAKE2 (code) ────────────│ user enters/scans code
     │                       │───── SPAKE2 ──────────────────►│
     │                       │  both now share a strong key   │
     │                       │── token, encrypted with key ──►│ stores token
     │                       │   stores only hash(token)      │
     │                       │                                │
     │                       │◄─ later: Authorization: Bearer <token>
```

- ✅ Each client gets its **own** random token (256-bit). There is no single
  shared API key.
- ✅ The client stores the token. The server stores only a hash of it, like a
  password, so a leaked server database doesn't leak usable tokens.
- ✅ The dashboard lists paired clients (name, paired date, last seen) and can
  revoke one without affecting the others.
- ✅ Pairing runs over the server's normal port, not 47820–47824, so the
  server needs one port only. The client connects out, which fits the
  outbound-only rule.

## 5. Network ✅

- ✅ Server: inbound and outbound allowed.
- ✅ Client: outbound only. Unchanged from today, including in server mode.
- ✅ Bind address default `127.0.0.1`, configurable.
- ✅ Default port `9585`, configurable. Checked against the IANA port
  registry (updated 2026-12-16): 9585 is **unassigned** (range 9560–9591).

### 5.1 Ways to reach the server
| Path | How it works with the `127.0.0.1` default | Status |
|---|---|---|
| Reverse proxy (Nginx + certbot) | Nginx on the same host proxies to `127.0.0.1:9585`, TLS at Nginx | ✅ Main deployment |
| Tailscale | `tailscale serve` proxies to `127.0.0.1:9585` and adds HTTPS | ✅ Supported option |
| Plain LAN | Admin changes the bind address; no TLS | ✅ Possible, not the default |
| Port forward | Only behind TLS | ✅ Possible, recommended against |

✅ Warn in the log and dashboard when the admin changes the bind address
away from `127.0.0.1` (for example to `0.0.0.0` or a LAN IP) and nothing in
front adds TLS.
- The dashboard warning has a `?` button. Clicking it explains: passwords
  and tokens travel across the network unencrypted, so anyone on that
  network can read them. This is very insecure and not recommended, but it
  is the admin's choice and is allowed.

### 5.2 Rate limiting behind a proxy ✅
Every request reaches the server from the proxy's IP, so a naive limit
counts everyone as one visitor: one attacker locks everyone out.

✅ Decided:
- Config option `trusted_proxies`, default `["127.0.0.1"]`, which fits the
  loopback default.
- Read the client IP from `X-Forwarded-For` **only** when the request comes
  from a trusted proxy. From anyone else, ignore the header (it can be faked).
- Nginx must overwrite the header, not append to it:
  `proxy_set_header X-Forwarded-For $remote_addr;`
  Common mistake: `$proxy_add_x_forwarded_for` keeps whatever the visitor sent.
- ✅ The admin's Nginx config must be changed for this (one line in the
  `location` block that proxies to the server). The server setup docs get an
  easy, step-by-step Nginx section: where the config file usually is, the
  full example block to paste, how to test it (`nginx -t`) and reload it,
  and why `$remote_addr` and not `$proxy_add_x_forwarded_for`.
- ✅ `tailscale serve` also proxies from `127.0.0.1`, and needs no setup.
  Checked in Tailscale's source (`ipn/ipnlocal/serve.go`,
  `addProxyForwardedHeaders`): it **replaces** `X-Forwarded-For` with the
  visitor's tailnet IP (`Header.Set`, not append), and also sets
  `X-Forwarded-Proto` and `X-Forwarded-Host`. Client-sent copies are dropped.
- ✅ The server also reads `X-Forwarded-Proto` (only from a trusted proxy) to
  know whether TLS is in front. That feeds the "no TLS" warning in 5.1.
  The Nginx docs therefore also include
  `proxy_set_header X-Forwarded-Proto $scheme;`.

## 6. Install paths ✅

### 6.1 Binary + systemd script
- ✅ System service (`/etc/systemd/system/`), not a `systemctl --user` service.
- Runs as a dedicated system user with no login shell.
- `StateDirectory=` for data (`/var/lib/<name>`), files `600`.
- Hardening: `NoNewPrivileges=`, `ProtectSystem=strict`, `ProtectHome=`, etc.

### 6.2 Docker Compose
- ✅ `network_mode: host`. The default bridge network blocks the UDP discovery
  broadcasts (Tuya 6666/6667/7000, Kasa 9999).
- Data in a volume.
- ✅ GitHub Actions builds the image and publishes it to GHCR (GitHub's own
  image registry). The Compose file only points at it.

## 7. Updates ✅

- ✅ GitHub Actions builds and publishes the server binary and Docker image
  with each release.
- ✅ systemd install: same update flow as the client (`updates.rs`), shown in
  the dashboard's About tab.
- ✅ Docker install: `docker compose pull && docker compose up -d`, like
  other self-hosted services. The dashboard can still show "update available".
- ✅ systemd catch solved: `ProtectSystem=strict` stops the service user
  overwriting a binary in `/usr/local/bin`, so the binary is installed in a
  folder the service user owns: `/opt/<name>/`, with `ReadWritePaths=` for it.

## 8. Live device state ✅

- ✅ The server is the source of truth. Clients poll it on a timer.
- ✅ Mobile: poll only in the foreground, never in the background.
- ✅ Desktop: short interval in the foreground, longer in the background.
- The client already has this: Settings → refresh interval
  (`refresh_interval`, default 30 s), and it already skips refreshes while
  the window is hidden.
- ✅ Foreground (desktop + mobile): reuse `refresh_interval` (default 30 s)
  for both modes.
- ✅ Mobile background: no polling (already how it works).
- ✅ Desktop background: polls instead of skipping, at a **multiplier** of the
  foreground interval rather than a fixed time.
  ✅ ×10 (with the 30 s default: 5 min).
  ✅ If foreground refresh is off, background refresh is off too. Off means off.
- ✅ The server polls the devices on its own timer and hands clients its
  latest copy. Device traffic stays the same no matter how many clients poll.
- ✅ The server polls the devices every 10 s.
- ✅ When a client toggles a device, the server updates its copy immediately,
  so the next client to ask already sees the new state.

## 9. Storage, secrets and backup

- Server stores the device list, Tuya local keys, admin hash, client token
  hashes and settings.
- ✅ Files readable by the service user only.
- ✅ Backup: export as a JSON file from the dashboard (reusing the export
  logic). Show a warning that the file contains device keys and must be kept
  safe.
- ✅ Restore: import that JSON on a new server, to move or recover a server.
- ✅ Paired client token hashes are included, so clients keep working after
  a move. The export warning covers them along with the device keys.

## 10. Security headers and logging ✅

- ✅ CORS / CSRF: the API accepts only its own origin; `SameSite` cookies.
- ✅ Logging: log every outcome path and mask secrets (tokens, keys,
  passwords), as the app already does.

## 11. API versioning ✅

Problem: the server usually gets updated before the clients do.

✅ An **API version** number, separate from the app version.
- It only goes up when the API changes in a way that breaks old clients.
  Bug-fix and feature releases that don't break anything leave it alone.
- The server supports a range, for example `min = 2, current = 3`.
- The client sends its API version on every request (or at connect).
  - In range → works.
  - Too old → client shows "Update the app to use this server".
  - Newer than the server → client shows "The server needs an update".
- The server keeps the previous API version working for at least one
  release, so updating the server first doesn't cut off clients right away.

## 12. Client app UI (server mode)

Today the app has tabs Home / About (+ hidden Debug), and Settings opens
from the ⚙ on About. Server mode adds to that, it doesn't change the shell.

### 12.1 Switching mode ✅
- ✅ A setting in the client switches between Local and Server.
- ✅ It lives in a new **Connection** section at the top of Settings.

### 12.2 Connecting to a server ✅
- ✅ One address box. Accepts a LAN IP, a private (Tailscale) IP, either with
  a port, or a reverse-proxy domain.
- ✅ The client sends a test request to the server. **Connect** is enabled
  only when it's a valid server.
- ✅ Not valid → ✗ icon plus a reason.

```
[ address box ] ──► test request ──► ✓ Server found · v1.2.0   [Connect]
                                 └─► ✗ <reason>                [Connect] disabled
                     [Connect] ──► enter / scan pairing code ──► paired
                               ──► "Keep local devices?"  (default: Keep)
```

✅ The test request: `GET /api/hello`, no login needed. Returns only a
marker that says "this is a SmartHome server" and the API version range.

✅ Reasons the ✗ can give (each is a different fix for the user):

| What happened | Message idea |
|---|---|
| No answer / refused / DNS fails | Can't reach the server |
| Answered, but not a SmartHome server | That address isn't a SmartHome server |
| Certificate invalid or expired | The server's HTTPS certificate isn't valid |
| App's API version too old | Update this app to use that server |
| Server's API version too old | That server needs an update |

✅ Address without `http://` or `https://`: try `https://` first. Fall back
to `http://` only for an IP address, and show the unencrypted warning. Common mistake: quietly falling back to `http://`
for a domain, which hides a broken proxy setup.

### 12.3 Showing which mode is active ✅
- ✅ A small status pill on Home's banner: `● Local` or `● Server`.
- ✅ It never shows the server's domain or IP.
- ✅ Turns into `● Server unreachable` when polls fail. ✅ With a retry.

### 12.4 What changes in server mode
✅ Settings that the server now owns are hidden or shown as
"Managed by the server": scanning, Tuya cloud keys, Export/Import.
Client-only settings stay: theme, refresh interval, tray / autostart.

✅ Special states:
- Server unreachable → tiles greyed, banner with retry. Nothing is lost.
- Token revoked (server answers 401) → "This device was removed from the
  server" → back to the connect screen.
- **Disconnect** button → deletes the token on this client, back to Local.

✅ **A paired client can only control devices.** Adding, editing and
configuring devices, rooms and groups, and scanning, happen only in the
server's web dashboard.
- ✅ So in server mode the client hides Home's ✎ (edit) and ＋ (add).
- Later idea, not planned: an admin role for chosen clients. Skipped for
  now because it needs its own authorization and security design.

## 13. Server dashboard UI

Same look as the client (title + version top-left, pill tabs, themes).
Desktop-only parts (tray, autostart, start minimized) don't exist here.

### 13.1 Before login ✅
- **First run:** setup code (from `journalctl` / `docker logs`) + new admin
  password, with live rule checks (12–96 chars, breached-password result).
- **Login:** password only (single admin). After lockout, shows how long to
  wait.
- Session expired (30 min idle / 6 h) → back to login with a short note.

### 13.2 Tabs ✅

```
Home     – devices, rooms, groups (full edit, like the client)
Clients  – paired clients
Console  – server log (masked secrets, like the app)
About    – version, update status, ⚙ → Settings
```

**Clients tab**
- List: name, platform, paired date, last seen, last IP.
- **Add client** → shows code + QR (reuses the Export modal look), 120 s.
- **Revoke** per client, with a confirm.

### 13.3 Server Settings sections ✅
| Section | Contents |
|---|---|
| Theme | Same 10 themes. ✅ Saved on the server, so it follows the admin to any browser |
| Devices | Server poll interval (default 10 s), auto scan, scan on failure |
| Tuya cloud | Same fields as the client |
| Security | Change password, log out all sessions |
| Backup | Export JSON (with the sensitive-file warning), Restore |
| Updates | Pre-release channel, check now. systemd: install. Docker: show the `docker compose pull && docker compose up -d` command |
| Network | Bind address, port, trusted proxies |

✅ Network settings: both. The config file is the source of truth, and the
dashboard edits it.
- ✅ Changes are applied on trial with a countdown, like a PC display-settings
  change: if nobody confirms in time, they revert automatically.
- ✅ The dashboard shows the exact config file path, so the admin can always
  fix it by hand from a terminal if everything else fails.

✅ How the trial should work:
```
Admin saves new address/port
  └─► server writes new settings as "pending", remembers the old ones
  └─► server restarts its listener on the new address
  └─► browser goes to the new address → "Keep these settings? 60 s"
        ├─ Keep clicked   → pending becomes the real config
        └─ no answer      → server reverts to the old settings by itself
```
- Common mistake: running the countdown in the browser. If the new address
  is broken, the browser can't reach the server to tell it to revert. The
  timer must run **on the server**.
- ✅ The new address is a different origin, so the login cookie doesn't come
  along. The redirect carries a one-time confirm code, so the Keep page
  works without logging in again before the timer runs out.
  - The code is random, works once, and only for this one pending change.
  - It expires with the countdown.
  - It can only confirm or revert. It is not a login.
- ✅ Countdown length is a setting: 15 s, 30 s or 60 s. Default 60 s.

### 13.4 Warnings banner ✅
- Non-loopback bind without TLS, with the `?` explainer (section 5.1).
- ✅ Also: breached-password check fell back / failed, update available.
