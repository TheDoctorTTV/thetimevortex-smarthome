//! Windows and Linux only: the tray icon, hiding the window to it, and
//! starting with the system. One running copy is enforced by
//! tauri-plugin-single-instance in `run()` (lib.rs). See "System tray" in Docs.md.

use std::sync::atomic::{AtomicBool, Ordering};
use tauri::{AppHandle, Emitter, Manager};

/// Added to the command line of the start-with-system entry, so a launch at
/// login can be told apart from the user opening the app.
pub const AUTOSTART_ARG: &str = "--autostart";

const NAME: &str = "TheTimeVortex SmartHome";
const WEBSITE: &str = "https://thetimevortex.net";

/// Whether a tray icon is showing. The window is only ever hidden (close to
/// tray, start minimized) while it is, or there'd be no way to get it back.
#[derive(Default)]
pub struct Tray(AtomicBool);

pub fn tray_available(app: &AppHandle) -> bool {
    app.try_state::<Tray>().is_some_and(|t| t.0.load(Ordering::Relaxed))
}

/* ------------------------------------------------------------ window */

pub fn show(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}

/// Left click on the tray icon: hide the window if it's on screen, else bring it back.
fn toggle(app: &AppHandle) {
    let Some(w) = app.get_webview_window("main") else { return };
    if w.is_visible().unwrap_or(false) && !w.is_minimized().unwrap_or(false) {
        let _ = w.hide();
        crate::debug!("Tray click: window hidden");
    } else {
        show(app);
        crate::debug!("Tray click: window shown");
    }
}

/* ------------------------------------------------------------ tray menu */

#[derive(Clone, Copy, PartialEq)]
enum Action {
    Show,
    CheckUpdates,
    Website,
    GitHub,
    Quit,
}

/// The right-click menu, top to bottom. `None` is a separator.
const MENU: [Option<(&str, Action)>; 7] = [
    Some(("Show TheTimeVortex SmartHome", Action::Show)),
    Some(("Check for updates", Action::CheckUpdates)),
    None,
    Some(("Visit thetimevortex.net", Action::Website)),
    Some(("TheTimeVortex SmartHome on GitHub", Action::GitHub)),
    None,
    Some(("Quit", Action::Quit)),
];

fn run_action(app: &AppHandle, action: Action) {
    if let Some((label, _)) = MENU.iter().flatten().find(|(_, a)| *a == action) {
        crate::info!("Tray menu: {label}");
    }
    match action {
        Action::Show => show(app),
        Action::CheckUpdates => {
            show(app);
            // app.js opens About and runs the same check as its button.
            let _ = app.emit("tray-check-updates", ());
        }
        Action::Website => {
            let _ = open_url(app, WEBSITE);
        }
        Action::GitHub => {
            let _ = open_url(app, &format!("https://github.com/{}", crate::REPO));
        }
        Action::Quit => app.exit(0),
    }
}

/// Opens a web link in the default browser. Used by the tray menu and by
/// every link in the UI (the `open_link` command). Logs what happened.
pub fn open_url(app: &AppHandle, url: &str) -> Result<(), String> {
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        crate::warn!("Refused to open {url}: only web links are allowed");
        return Err("Only web links can be opened".into());
    }
    crate::debug!("Opening {url} in the default browser…");
    #[cfg(target_os = "linux")]
    if std::env::var_os("APPDIR").is_some() {
        match open_url_clean_env(url) {
            Ok(()) => return Ok(()),
            Err(e) => crate::warn!("xdg-open with a clean environment failed ({e}); trying the usual way"),
        }
    }
    use tauri_plugin_opener::OpenerExt;
    match app.opener().open_url(url, None::<&str>) {
        // Only means the launcher (xdg-open, start…) started without an
        // immediate error; a failure after that can't be seen from here.
        Ok(()) => {
            crate::info!("Handed {url} to the system's browser launcher");
            Ok(())
        }
        Err(e) => {
            crate::warn!("Couldn't open {url}: {e}");
            Err(e.to_string())
        }
    }
}

/// Inside the AppImage, the bundled GTK's startup hook points GTK_PATH,
/// GIO_MODULE_DIR, XDG_DATA_DIRS and others at the AppImage's own (Debian)
/// files, and main.rs sets GDK_BACKEND and WEBKIT_*. A browser started with
/// those inherits them and quietly fails to start (tested with a Flatpak
/// browser on KDE: xdg-open exits 0, nothing opens). So run xdg-open with the
/// environment the user's session had. See "Opening links" in Docs.md.
#[cfg(target_os = "linux")]
fn open_url_clean_env(url: &str) -> Result<(), String> {
    use std::process::{Command, Stdio};
    let mut cmd = Command::new("xdg-open");
    cmd.arg(url).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    let removed = clean_appimage_env(&mut cmd);
    crate::debug!("Starting xdg-open without the AppImage's variables: {}", removed.join(", "));
    let mut child = cmd.spawn().map_err(|e| e.to_string())?;
    crate::info!("Opening {url} with xdg-open");
    // Reap it, and report a launcher that gave up (it exits once the browser
    // has the link, or straight away when it couldn't hand it over).
    let url = url.to_string();
    std::thread::spawn(move || match child.wait() {
        Ok(s) if s.success() => crate::debug!("xdg-open finished for {url}"),
        Ok(s) => crate::warn!("xdg-open couldn't open {url} ({s})"),
        Err(e) => crate::warn!("Lost track of xdg-open for {url}: {e}"),
    });
    Ok(())
}

/// Takes out of `cmd`'s environment everything that belongs to the AppImage,
/// not the user's session. Returns the names it changed, for the log.
#[cfg(target_os = "linux")]
fn clean_appimage_env(cmd: &mut std::process::Command) -> Vec<String> {
    // Set by the GTK hook or main.rs with values that aren't the session's.
    const ALWAYS: [&str; 9] = [
        "GTK_THEME",
        "GDK_BACKEND",
        "WEBKIT_DISABLE_DMABUF_RENDERER",
        "WEBKIT_FORCE_DMABUF_RENDERER",
        "APPDIR",
        "APPIMAGE",
        "ARGV0",
        "OWD",
        "GTK_DATA_PREFIX",
    ];
    // Lists of folders: keep the session's own entries.
    const PATH_LISTS: [&str; 5] = ["XDG_DATA_DIRS", "XDG_CONFIG_DIRS", "PATH", "LD_LIBRARY_PATH", "GI_TYPELIB_PATH"];
    let Some(appdir) = std::env::var_os("APPDIR").and_then(|d| d.into_string().ok()) else {
        return Vec::new();
    };
    let appdir = appdir.trim_end_matches('/').to_string();
    let mut changed = Vec::new();
    for (key, value) in std::env::vars_os() {
        let (Some(key), Some(value)) = (key.to_str(), value.to_str()) else { continue };
        if ALWAYS.contains(&key) {
            cmd.env_remove(key);
        } else if !value.contains(&appdir) {
            continue;
        } else if PATH_LISTS.contains(&key) {
            let kept: Vec<&str> = value.split(':').filter(|p| !p.is_empty() && !p.starts_with(&appdir)).collect();
            if kept.is_empty() {
                cmd.env_remove(key);
            } else {
                cmd.env(key, kept.join(":"));
            }
        } else {
            // GTK_PATH, GIO_MODULE_DIR, GSETTINGS_SCHEMA_DIR, GDK_PIXBUF_MODULE_FILE…
            cmd.env_remove(key);
        }
        changed.push(key.to_string());
    }
    changed.sort();
    changed
}

fn tray_image() -> Result<tauri::image::Image<'static>, String> {
    tauri::image::Image::from_bytes(include_bytes!("../icons/128x128.png")).map_err(|e| e.to_string())
}

/* ------------------------------------------------------------ tray: Linux */

#[cfg(target_os = "linux")]
struct LinuxTray {
    app: AppHandle,
    icon: ksni::Icon,
}

#[cfg(target_os = "linux")]
impl ksni::Tray for LinuxTray {
    fn id(&self) -> String {
        "com.thetimevortex.smarthome".into()
    }

    fn title(&self) -> String {
        NAME.into()
    }

    fn icon_pixmap(&self) -> Vec<ksni::Icon> {
        vec![self.icon.clone()]
    }

    fn activate(&mut self, _x: i32, _y: i32) {
        toggle(&self.app);
    }

    fn watcher_offline(&self, _reason: ksni::OfflineReason) -> bool {
        // The panel holding the tray went away (crashed, or the desktop
        // changed). Bring the window back so it isn't stuck hidden.
        self.app.state::<Tray>().0.store(false, Ordering::Relaxed);
        show(&self.app);
        crate::warn!("The system tray went away; closing the window now quits the app");
        false
    }

    fn menu(&self) -> Vec<ksni::MenuItem<Self>> {
        MENU.iter()
            .map(|item| match *item {
                None => ksni::MenuItem::Separator,
                Some((label, action)) => ksni::menu::StandardItem {
                    label: label.into(),
                    activate: Box::new(move |t: &mut Self| run_action(&t.app, action)),
                    ..Default::default()
                }
                .into(),
            })
            .collect()
    }
}

#[cfg(target_os = "linux")]
fn create_tray(app: &AppHandle) -> Result<(), String> {
    use ksni::blocking::TrayMethods;
    let image = tray_image()?;
    let icon = ksni::Icon {
        width: image.width() as i32,
        height: image.height() as i32,
        // StatusNotifierItem wants ARGB, big-endian; the PNG decodes to RGBA.
        data: image.rgba().chunks_exact(4).flat_map(|p| [p[3], p[0], p[1], p[2]]).collect(),
    };
    // Fails when nothing on the desktop shows tray icons (e.g. GNOME
    // without the AppIndicator extension).
    let handle = LinuxTray { app: app.clone(), icon }.spawn().map_err(|e| e.to_string())?;
    crate::info!("Tray icon ready (StatusNotifierItem via ksni)");
    // The tray lives as long as the app. Exiting the process removes it.
    std::mem::forget(handle);
    Ok(())
}

/* ------------------------------------------------------------ tray: Windows */

/// Without the `windows-tray` feature (build-windows.sh turns it on) there
/// is no icon, and the app behaves as if Windows had no tray.
#[cfg(all(target_os = "windows", not(feature = "windows-tray")))]
fn create_tray(_app: &AppHandle) -> Result<(), String> {
    Err("built without the windows-tray feature".into())
}

#[cfg(all(target_os = "windows", feature = "windows-tray"))]
fn create_tray(app: &AppHandle) -> Result<(), String> {
    use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
    use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};

    let err = |e: tauri::Error| e.to_string();
    let menu = Menu::new(app).map_err(err)?;
    for (i, item) in MENU.iter().enumerate() {
        match item {
            None => menu.append(&PredefinedMenuItem::separator(app).map_err(err)?),
            Some((label, _)) => menu.append(&MenuItem::with_id(app, i.to_string(), label, true, None::<&str>).map_err(err)?),
        }
        .map_err(err)?;
    }
    TrayIconBuilder::with_id("main")
        .icon(tray_image()?)
        .tooltip(NAME)
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| {
            let action = event.id.as_ref().parse::<usize>().ok().and_then(|i| MENU.get(i).copied().flatten());
            if let Some((_, action)) = action {
                run_action(app, action);
            }
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = event {
                toggle(tray.app_handle());
            }
        })
        // Tauri keeps the icon alive after the returned handle is dropped.
        .build(app)
        .map_err(err)?;
    crate::info!("Tray icon ready");
    Ok(())
}

/* ------------------------------------------------------------ start with the system */

/// The command the start-with-system entry runs: this exe, or on Linux the
/// AppImage file itself (current_exe is inside its temporary mount).
fn launch_path() -> Result<std::path::PathBuf, String> {
    #[cfg(target_os = "linux")]
    if let Some(p) = std::env::var_os("APPIMAGE").filter(|p| !p.is_empty()) {
        return Ok(p.into());
    }
    std::env::current_exe().map_err(|e| e.to_string())
}

/// Linux: `~/.config/autostart/com.thetimevortex.smarthome.desktop`, which
/// every desktop that follows the XDG autostart spec runs at login.
#[cfg(target_os = "linux")]
pub fn set_autostart(app: &AppHandle, enabled: bool) -> Result<(), String> {
    let dir = app.path().config_dir().map_err(|e| e.to_string())?.join("autostart");
    let file = dir.join("com.thetimevortex.smarthome.desktop");
    if !enabled {
        return match std::fs::remove_file(&file) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(format!("Couldn't remove {}: {e}", file.display())),
            _ => {
                crate::info!("Start with the system: removed {}", file.display());
                Ok(())
            }
        };
    }
    let path = launch_path()?;
    let path = path.to_str().ok_or("The app's path isn't valid UTF-8")?;
    // Desktop entry Exec quoting: backslash-escape " ` $ \ inside the quotes,
    // then every backslash is doubled again by the key-file format.
    let mut exec = String::from("\"");
    for c in path.chars() {
        match c {
            '\n' | '\r' | '\t' => return Err("The app's path has a character an autostart entry can't hold".into()),
            '"' | '`' | '$' => { exec.push_str("\\\\"); exec.push(c); }
            '\\' => exec.push_str("\\\\\\\\"),
            '%' => exec.push_str("%%"),
            _ => exec.push(c),
        }
    }
    exec.push_str("\" ");
    exec.push_str(AUTOSTART_ARG);
    let entry = format!(
        "[Desktop Entry]\nType=Application\nName={NAME}\nExec={exec}\nTerminal=false\nX-GNOME-Autostart-enabled=true\n"
    );
    if std::fs::read_to_string(&file).is_ok_and(|old| old == entry) {
        crate::debug!("Start with the system: {} is up to date", file.display());
        return Ok(());
    }
    std::fs::create_dir_all(&dir).map_err(|e| format!("Couldn't create {}: {e}", dir.display()))?;
    std::fs::write(&file, entry).map_err(|e| format!("Couldn't write {}: {e}", file.display()))?;
    crate::info!("Start with the system: wrote {} (runs {path})", file.display());
    Ok(())
}

/// Windows: a value under HKCU\...\CurrentVersion\Run, named after the app.
#[cfg(target_os = "windows")]
pub fn set_autostart(_app: &AppHandle, enabled: bool) -> Result<(), String> {
    use winreg::{enums::HKEY_CURRENT_USER, RegKey};
    let (run, _) = RegKey::predef(HKEY_CURRENT_USER)
        .create_subkey(r"Software\Microsoft\Windows\CurrentVersion\Run")
        .map_err(|e| format!("Couldn't open the startup list: {e}"))?;
    if !enabled {
        return match run.delete_value(NAME) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(format!("Couldn't remove the startup entry: {e}")),
            _ => {
                crate::info!("Start with the system: removed the registry entry");
                Ok(())
            }
        };
    }
    let command = format!("\"{}\" {AUTOSTART_ARG}", launch_path()?.display());
    run.set_value(NAME, &command).map_err(|e| format!("Couldn't add the startup entry: {e}"))?;
    crate::info!("Start with the system: registry entry runs {command}");
    Ok(())
}

/* ------------------------------------------------------------ startup */

/// Creates the tray icon and refreshes the start-with-system entry. Returns
/// whether the window should stay hidden: "Start minimized" is on, this is a
/// launch at login, and there is a tray icon to bring it back from.
pub fn setup(app: &AppHandle, settings: &crate::config::Settings) -> bool {
    app.manage(Tray::default());
    match create_tray(app) {
        Ok(()) => app.state::<Tray>().0.store(true, Ordering::Relaxed),
        Err(e) => crate::warn!("No system tray ({e}); closing the window quits the app"),
    }
    // Point the entry at this copy, in case the exe or AppImage was moved.
    // Not in dev builds, which would point it at target/debug.
    if settings.start_with_system && !cfg!(debug_assertions) {
        if let Err(e) = set_autostart(app, true) {
            crate::warn!("Couldn't update the start-with-system entry: {e}");
        }
    }
    let at_login = std::env::args().any(|a| a == AUTOSTART_ARG);
    if at_login {
        crate::info!("Started at login");
    }
    settings.start_minimized && at_login && tray_available(app)
}
