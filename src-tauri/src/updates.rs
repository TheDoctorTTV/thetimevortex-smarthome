//! App updates from GitHub releases.
//!
//! Two channels, like Stream247: "release" lists only normal releases and
//! "prerelease" lists only pre-releases. Any listed version can be installed
//! (update, reinstall or downgrade). Installing downloads this platform's file
//! from the release and swaps it in:
//!
//! - Linux: replaces the running AppImage, then restarts.
//! - Windows: renames the running exe to `<exe>.old`, puts the new one in its
//!   place, then restarts. The `.old` file is deleted on the next launch.
//! - Android: saves the apk to the cache folder and opens Android's installer
//!   (see `ApkInstallerPlugin.kt`).

use crate::REPO;
use serde::Serialize;
use serde_json::Value;
use std::cmp::Ordering;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering as AtomicOrdering};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};
#[cfg(any(target_os = "android", target_os = "linux", windows))]
use tauri::Manager;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Set while an install runs, so a second click can't start another one.
static INSTALLING: AtomicBool = AtomicBool::new(false);

// ------------------------------------------------------------- versions

/// "v1.2.0-alpha2" -> ([1, 2, 0], ["alpha", "2"])
fn version_parts(v: &str) -> (Vec<u64>, Vec<String>) {
    let v = v.trim().trim_start_matches(['v', 'V']).to_lowercase();
    let n = v.find(|c: char| !c.is_ascii_digit() && c != '.').unwrap_or(v.len());
    let core = v[..n]
        .trim_end_matches('.')
        .split('.')
        .filter_map(|s| s.parse().ok())
        .collect();
    let suffix = v[n..].replace("pre-release", "prerelease").replace("pre release", "prerelease");
    // Split the suffix into runs of letters and runs of digits.
    let mut tokens = Vec::new();
    let mut cur = String::new();
    for c in suffix.chars() {
        if !c.is_ascii_alphanumeric() {
            if !cur.is_empty() {
                tokens.push(std::mem::take(&mut cur));
            }
            continue;
        }
        let switches = cur.chars().next().is_some_and(|p| p.is_ascii_digit() != c.is_ascii_digit());
        if switches {
            tokens.push(std::mem::take(&mut cur));
        }
        cur.push(c);
    }
    if !cur.is_empty() {
        tokens.push(cur);
    }
    (core, tokens)
}

/// Compares versions. A version without a suffix is newer than the same
/// version with one ("1.0" > "1.0-alpha2" > "1.0-alpha1").
pub fn compare(a: &str, b: &str) -> Ordering {
    let (ac, at) = version_parts(a);
    let (bc, bt) = version_parts(b);
    for i in 0..ac.len().max(bc.len()) {
        let c = ac.get(i).unwrap_or(&0).cmp(bc.get(i).unwrap_or(&0));
        if c != Ordering::Equal {
            return c;
        }
    }
    match (at.is_empty(), bt.is_empty()) {
        (true, false) => return Ordering::Greater,
        (false, true) => return Ordering::Less,
        _ => {}
    }
    for (a, b) in at.iter().zip(bt.iter()) {
        let c = match (a.parse::<u64>(), b.parse::<u64>()) {
            (Ok(a), Ok(b)) => a.cmp(&b),
            (Ok(_), Err(_)) => Ordering::Less,
            (Err(_), Ok(_)) => Ordering::Greater,
            _ => a.cmp(b),
        };
        if c != Ordering::Equal {
            return c;
        }
    }
    at.len().cmp(&bt.len())
}

// ------------------------------------------------------------- releases

#[derive(Serialize, Clone)]
pub struct Release {
    /// Tag without the leading "v".
    pub version: String,
    pub name: String,
    pub date: String,
    pub url: String,
    /// Release notes as written on GitHub (Markdown); shown in the
    /// Release notes dialog on the About tab.
    pub body: String,
    /// "newer", "same" or "older" than the running app.
    pub relation: &'static str,
    /// This platform's file in the release; empty if there is none.
    pub asset_name: String,
    pub asset_url: String,
}

#[derive(Serialize)]
pub struct UpdateInfo {
    pub current: String,
    pub prerelease: bool,
    /// Newest first.
    pub releases: Vec<Release>,
    /// Newest version in the channel ("" if the channel is empty).
    pub newest: String,
    /// The channel has something newer than the running app.
    pub newer: bool,
    /// The running app is newer than everything in the channel.
    pub ahead: bool,
    /// In-app install works on this platform/build.
    pub can_install: bool,
    /// Why it doesn't, when `can_install` is false.
    pub install_note: String,
    pub releases_url: String,
}

fn client(timeout: Duration) -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .timeout(timeout)
        .user_agent(concat!("TheTimeVortex-SmartHome/", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|e| e.to_string())
}

fn text(v: &Value, key: &str) -> String {
    v.get(key).and_then(Value::as_str).unwrap_or("").to_string()
}

/// The file in a release that installs on this platform.
fn pick_asset(assets: &[Value]) -> Option<(String, String)> {
    let ext = if cfg!(target_os = "android") {
        ".apk"
    } else if cfg!(windows) {
        ".exe"
    } else if cfg!(target_os = "linux") {
        ".appimage"
    } else {
        return None;
    };
    let arch = std::env::consts::ARCH;
    let other_arch = |n: &str| {
        let arm = n.contains("aarch64") || n.contains("arm64");
        let x86 = n.contains("x86_64") || n.contains("amd64");
        (arm && arch != "aarch64") || (x86 && arch != "x86_64")
    };
    let mut found: Vec<(String, String)> = assets
        .iter()
        .map(|a| (text(a, "name"), text(a, "browser_download_url")))
        .filter(|(n, u)| {
            let n = n.to_lowercase();
            n.ends_with(ext) && !u.is_empty() && (ext == ".apk" || !other_arch(&n))
        })
        .collect();
    // Prefer a file that names this CPU.
    found.sort_by_key(|(n, _)| !n.to_lowercase().contains(arch));
    found.into_iter().next()
}

/// Every published release in one channel, newest first.
async fn fetch_channel(prerelease: bool) -> Result<Vec<Release>, String> {
    let http = client(Duration::from_secs(15))?;
    let mut all = Vec::new();
    for page in 1..=10 {
        let resp = http
            .get(format!("https://api.github.com/repos/{REPO}/releases?per_page=100&page={page}"))
            .send()
            .await
            .map_err(|e| format!("Couldn't reach GitHub: {e}"))?;
        if !resp.status().is_success() {
            return Err(format!("GitHub answered {}", resp.status()));
        }
        let body: Value = resp.json().await.map_err(|e| e.to_string())?;
        let list = body.as_array().ok_or("GitHub sent an unexpected answer")?;
        let count = list.len();
        all.extend(list.iter().cloned());
        if count < 100 {
            break;
        }
    }
    let mut releases: Vec<Release> = all
        .iter()
        .filter(|r| !r.get("draft").and_then(Value::as_bool).unwrap_or(false))
        .filter(|r| r.get("prerelease").and_then(Value::as_bool).unwrap_or(false) == prerelease)
        .map(|r| {
            let version = text(r, "tag_name").trim_start_matches(['v', 'V']).to_string();
            let assets = r.get("assets").and_then(Value::as_array).cloned().unwrap_or_default();
            let (asset_name, asset_url) = pick_asset(&assets).unwrap_or_default();
            let relation = match compare(&version, VERSION) {
                Ordering::Greater => "newer",
                Ordering::Equal => "same",
                Ordering::Less => "older",
            };
            Release {
                name: text(r, "name").trim().to_string(),
                date: text(r, "published_at"),
                url: text(r, "html_url"),
                body: text(r, "body").trim().to_string(),
                version,
                relation,
                asset_name,
                asset_url,
            }
        })
        .collect();
    releases.sort_by(|a, b| compare(&b.version, &a.version));
    Ok(releases)
}

pub async fn check(app: &AppHandle, prerelease: bool) -> Result<UpdateInfo, String> {
    let releases = fetch_channel(prerelease).await?;
    let newest = releases.first().map(|r| r.version.clone()).unwrap_or_default();
    let order = if newest.is_empty() { Ordering::Equal } else { compare(&newest, VERSION) };
    let channel = if prerelease { "pre-release" } else { "release" };
    if newest.is_empty() {
        info!("Update check: no {channel}s published yet");
    } else {
        info!(
            "Update check ({channel}s): newest {newest}, running {VERSION}{}",
            if order == Ordering::Greater { " (update available)" } else { "" }
        );
    }
    let (can_install, install_note) = match install_target(app) {
        Ok(_) => (true, String::new()),
        Err(e) => (false, e),
    };
    Ok(UpdateInfo {
        current: VERSION.to_string(),
        prerelease,
        releases,
        newer: order == Ordering::Greater,
        ahead: order == Ordering::Less,
        newest,
        can_install,
        install_note,
        releases_url: format!("https://github.com/{REPO}/releases"),
    })
}

// ------------------------------------------------------------- installing

/// Where the downloaded file goes: the file being replaced, or on Android
/// the apk handed to the system installer.
fn install_target(app: &AppHandle) -> Result<PathBuf, String> {
    #[cfg(target_os = "linux")]
    {
        app.env()
            .appimage
            .map(PathBuf::from)
            .ok_or_else(|| "In-app install only works in the AppImage. Get the new version from GitHub instead.".to_string())
    }
    #[cfg(windows)]
    {
        tauri::process::current_binary(&app.env()).map_err(|e| format!("Can't find this app's exe: {e}"))
    }
    #[cfg(target_os = "android")]
    {
        app.path()
            .app_cache_dir()
            .map(|d| d.join("update.apk"))
            .map_err(|e| format!("No cache folder: {e}"))
    }
    #[cfg(not(any(target_os = "linux", windows, target_os = "android")))]
    {
        let _ = app;
        Err("In-app install isn't supported on this platform.".to_string())
    }
}

/// `dir/name` -> `dir/name<suffix>`
fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut s = path.as_os_str().to_owned();
    s.push(suffix);
    PathBuf::from(s)
}

#[derive(Serialize, Clone)]
struct Progress {
    done: u64,
    total: u64,
}

async fn download(app: &AppHandle, url: &str, dest: &Path) -> Result<(), String> {
    use std::io::Write;
    let http = client(Duration::from_secs(30 * 60))?;
    let mut resp = http
        .get(url)
        .send()
        .await
        .map_err(|e| format!("Download failed: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("Download failed: GitHub answered {}", resp.status()));
    }
    let total = resp.content_length().unwrap_or(0);
    if let Some(dir) = dest.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let mut file = std::fs::File::create(dest).map_err(|e| format!("Can't write {}: {e}", dest.display()))?;
    let mut done = 0u64;
    let mut last = Instant::now() - Duration::from_secs(1);
    while let Some(chunk) = resp.chunk().await.map_err(|e| format!("Download failed: {e}"))? {
        file.write_all(&chunk).map_err(|e| e.to_string())?;
        done += chunk.len() as u64;
        if last.elapsed() >= Duration::from_millis(200) {
            let _ = app.emit("update-progress", Progress { done, total });
            last = Instant::now();
        }
    }
    file.sync_all().map_err(|e| e.to_string())?;
    let _ = app.emit("update-progress", Progress { done, total });
    if total > 0 && done != total {
        return Err(format!("Download stopped early ({done} of {total} bytes)"));
    }
    Ok(())
}

/// Catches a wrong or broken file before it replaces the app.
fn check_file_type(path: &Path) -> Result<(), String> {
    use std::io::Read;
    let mut head = [0u8; 4];
    std::fs::File::open(path)
        .and_then(|mut f| f.read_exact(&mut head))
        .map_err(|_| "The downloaded file is empty or unreadable".to_string())?;
    let ok = if cfg!(target_os = "android") {
        head.starts_with(b"PK") // apk = zip
    } else if cfg!(windows) {
        head.starts_with(b"MZ")
    } else {
        head == *b"\x7fELF"
    };
    if ok {
        Ok(())
    } else {
        Err("The downloaded file isn't a valid app for this platform".to_string())
    }
}

/// Downloads `version` from the channel and installs it. On desktop this
/// restarts the app and doesn't return on success.
pub async fn install(app: &AppHandle, version: &str, prerelease: bool) -> Result<String, String> {
    if INSTALLING.swap(true, AtomicOrdering::SeqCst) {
        return Err("An install is already running".into());
    }
    let result = install_inner(app, version, prerelease).await;
    INSTALLING.store(false, AtomicOrdering::SeqCst);
    if let Err(e) = &result {
        warn!("Update install failed: {e}");
    }
    result
}

async fn install_inner(app: &AppHandle, version: &str, prerelease: bool) -> Result<String, String> {
    let target = install_target(app)?;
    // Look the release up again here, so the download address always comes
    // from GitHub and never from the page.
    let releases = fetch_channel(prerelease).await?;
    let rel = releases
        .iter()
        .find(|r| compare(&r.version, version) == Ordering::Equal)
        .ok_or_else(|| format!("Version {version} isn't in this channel"))?;
    if rel.asset_url.is_empty() {
        return Err(format!("Release {} has no file for this platform", rel.version));
    }
    if !rel.asset_url.starts_with(&format!("https://github.com/{REPO}/releases/download/")) {
        return Err("The release file has an unexpected address".into());
    }

    let what = match rel.relation {
        "newer" => "Updating",
        "same" => "Reinstalling",
        _ => "Downgrading",
    };
    info!("{what} {VERSION} -> {} ({})", rel.version, rel.asset_name);

    // Download next to the target so the final rename stays on one filesystem.
    let part = with_suffix(&target, ".update-part");
    let downloaded = async {
        download(app, &rel.asset_url, &part).await?;
        check_file_type(&part)
    }
    .await;
    if let Err(e) = downloaded {
        let _ = std::fs::remove_file(&part);
        return Err(e);
    }
    apply(app, &target, &part, &rel.version).await
}

#[cfg(target_os = "linux")]
async fn apply(app: &AppHandle, target: &Path, part: &Path, version: &str) -> Result<String, String> {
    use std::os::unix::fs::PermissionsExt;
    let swap = std::fs::set_permissions(part, std::fs::Permissions::from_mode(0o755))
        .and_then(|_| std::fs::rename(part, target));
    if let Err(e) = swap {
        let _ = std::fs::remove_file(part);
        return Err(format!("Couldn't replace {}: {e}", target.display()));
    }
    info!("Installed {version}; restarting");
    app.restart()
}

#[cfg(windows)]
async fn apply(app: &AppHandle, target: &Path, part: &Path, version: &str) -> Result<String, String> {
    // Windows can't overwrite a running exe, but it can rename it.
    let old = with_suffix(target, ".old");
    let _ = std::fs::remove_file(&old);
    if let Err(e) = std::fs::rename(target, &old) {
        let _ = std::fs::remove_file(part);
        return Err(format!("Couldn't move the running app aside: {e}"));
    }
    if let Err(e) = std::fs::rename(part, target) {
        let _ = std::fs::rename(&old, target); // put the old one back
        let _ = std::fs::remove_file(part);
        return Err(format!("Couldn't put the new version in place: {e}"));
    }
    info!("Installed {version}; restarting");
    app.restart()
}

#[cfg(target_os = "android")]
async fn apply(app: &AppHandle, target: &Path, part: &Path, version: &str) -> Result<String, String> {
    std::fs::rename(part, target).map_err(|e| e.to_string())?;
    let plugin = app.state::<ApkInstaller>().0.clone();
    plugin
        .run_mobile_plugin_async::<Value>("install", serde_json::json!({ "path": target }))
        .await
        .map_err(|e| e.to_string())?;
    info!("Opened Android's installer for {version}");
    Ok("Android's installer is open. Confirm there to finish.".into())
}

#[cfg(not(any(target_os = "linux", windows, target_os = "android")))]
async fn apply(_: &AppHandle, _: &Path, _: &Path, _: &str) -> Result<String, String> {
    Err("In-app install isn't supported on this platform.".into())
}

/// Windows: delete the `<exe>.old` left by the last update. The old process
/// may still be exiting, so retry for a few seconds.
pub fn cleanup_after_update(app: &AppHandle) {
    #[cfg(windows)]
    if let Ok(exe) = tauri::process::current_binary(&app.env()) {
        let old = with_suffix(&exe, ".old");
        if old.exists() {
            std::thread::spawn(move || {
                for _ in 0..20 {
                    if std::fs::remove_file(&old).is_ok() || !old.exists() {
                        return;
                    }
                    std::thread::sleep(Duration::from_millis(500));
                }
            });
        }
    }
    #[cfg(not(windows))]
    let _ = app;
}

// ------------------------------------------------------------- Android plugin

/// Handle to `ApkInstallerPlugin.kt`, which opens Android's package installer.
#[cfg(target_os = "android")]
pub struct ApkInstaller(pub tauri::plugin::PluginHandle<tauri::Wry>);

#[cfg(target_os = "android")]
pub fn android_plugin() -> tauri::plugin::TauriPlugin<tauri::Wry> {
    tauri::plugin::Builder::new("apk-installer")
        .setup(|app, api| {
            let handle = api.register_android_plugin("com.thetimevortex.smarthome", "ApkInstallerPlugin")?;
            app.manage(ApkInstaller(handle));
            Ok(())
        })
        .build()
}

#[cfg(test)]
mod tests {
    use super::compare;
    use std::cmp::Ordering::*;

    #[test]
    fn ordering() {
        assert_eq!(compare("v0.1.0-alpha1", "0.1.0"), Less);
        assert_eq!(compare("0.1.0-alpha2", "0.1.0-alpha1"), Greater);
        assert_eq!(compare("0.1.0-alpha10", "0.1.0-alpha9"), Greater);
        assert_eq!(compare("0.1.0-beta1", "0.1.0-alpha5"), Greater);
        assert_eq!(compare("0.2.0-alpha1", "0.1.0"), Greater);
        assert_eq!(compare("v1.0", "1.0.0"), Equal);
    }
}
