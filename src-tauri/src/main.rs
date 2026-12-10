// Prevents an extra console window on Windows in release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    // Must run first: GTK reads GDK_BACKEND when it starts (inside run()),
    // and WebKit's helper processes inherit the WEBKIT_* variables.
    #[cfg(target_os = "linux")]
    linux_display_setup();
    thetimevortex_smarthome_lib::run()
}

/// Display backend and WebKit renderer for Linux. See "Linux display and GPU
/// rendering" in Docs.md.
#[cfg(target_os = "linux")]
fn linux_display_setup() {
    use std::env;

    // The AppImage's GTK hook (linuxdeploy-plugin-gtk) forces x11 before
    // main() runs, so an inherited value is not the user's choice: pick from
    // the session instead. Native Wayland on a Wayland session, X11 otherwise.
    let wayland = env::var_os("WAYLAND_DISPLAY").is_some()
        || (env::var("XDG_SESSION_TYPE").as_deref() == Ok("wayland")
            && env::var_os("DISPLAY").is_none());
    env::set_var("GDK_BACKEND", if wayland { "wayland" } else { "x11" });

    // Keep GPU rendering on. With WebKitGTK 2.46 and later, 1 turns GPU
    // rendering off altogether, not only DMA-BUF. A value the user set is kept.
    if env::var_os("WEBKIT_DISABLE_DMABUF_RENDERER").is_none() {
        env::set_var("WEBKIT_DISABLE_DMABUF_RENDERER", "0");
    }

    // The AppImage bundles Debian's WebKitGTK, whose disable-nvidia-dmabuf
    // patch switches NVIDIA to shared memory: every frame is read back from
    // the GPU and copied by the CPU. This is the patch's own opt-out;
    // upstream WebKit ignores it. A value the user set is kept.
    if env::var_os("WEBKIT_FORCE_DMABUF_RENDERER").is_none() {
        env::set_var("WEBKIT_FORCE_DMABUF_RENDERER", "1");
    }
}
