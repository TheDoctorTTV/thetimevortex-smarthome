//! What the app runs on, for the verbose log snapshot (`log_verbose_snapshot`
//! in lib.rs). Read from the system itself, never from the web engine: web
//! engines hide or fake hardware details to stop sites fingerprinting people
//! (WebKitGTK reports every GPU as "Apple GPU").
//!
//! Only generic facts: models, versions and sizes. Nothing that identifies a
//! person or one machine: no host or user name, serial number, GPU UUID or
//! MAC address.

/// `(label, value)` pairs, in the order they're logged. Facts a platform
/// can't tell are left out.
pub fn facts() -> Vec<(&'static str, String)> {
    let mut f = Vec::new();
    platform_facts(&mut f);
    if let Ok(n) = std::thread::available_parallelism() {
        f.push(("CPU threads", n.to_string()));
    }
    if let Some(gb) = total_ram_gb() {
        f.push(("RAM", format!("{gb:.1} GB")));
    }
    f
}

// ---------------------------------------------------------------- Linux

#[cfg(target_os = "linux")]
fn platform_facts(f: &mut Vec<(&'static str, String)>) {
    if let Some(os) = os_release() {
        f.push(("OS", os));
    }
    if let Some(k) = kernel() {
        f.push(("Kernel", k));
    }
    if let Some(cpu) = cpuinfo_model() {
        f.push(("CPU", cpu));
    }
    for gpu in linux_gpus() {
        f.push(("GPU", gpu));
    }
}

/// PRETTY_NAME from /etc/os-release ("CachyOS", "Ubuntu 22.04.5 LTS").
/// Inside the AppImage this is still the host's file.
#[cfg(target_os = "linux")]
fn os_release() -> Option<String> {
    let text = std::fs::read_to_string("/etc/os-release").ok()?;
    text.lines()
        .find_map(|l| l.strip_prefix("PRETTY_NAME="))
        .map(|v| v.trim_matches('"').to_string())
}

/// "model name" from /proc/cpuinfo (x86 only; ARM boards don't have it).
#[cfg(target_os = "linux")]
fn cpuinfo_model() -> Option<String> {
    let text = std::fs::read_to_string("/proc/cpuinfo").ok()?;
    text.lines()
        .find_map(|l| l.strip_prefix("model name"))
        .and_then(|v| v.split_once(':'))
        .map(|(_, v)| v.trim().to_string())
}

/// Every graphics card the kernel knows: `/sys/class/drm/cardN/device` gives
/// its PCI vendor and device ID and its driver; `pci.ids` turns the IDs into
/// a name. "NVIDIA Corporation GB205 [GeForce RTX 5070] (nvidia)".
#[cfg(target_os = "linux")]
fn linux_gpus() -> Vec<String> {
    let ids = std::fs::read_to_string("/usr/share/hwdata/pci.ids")
        .or_else(|_| std::fs::read_to_string("/usr/share/misc/pci.ids"))
        .ok();
    let Ok(dir) = std::fs::read_dir("/sys/class/drm") else {
        return Vec::new();
    };
    // card0, card1, … (not the card1-HDMI-A-1 connector entries).
    let mut cards: Vec<String> = dir
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.len() > 4 && n.starts_with("card") && n[4..].bytes().all(|b| b.is_ascii_digit()))
        .collect();
    cards.sort();
    let mut gpus = Vec::new();
    for card in cards {
        let dev = std::path::Path::new("/sys/class/drm").join(card).join("device");
        let id = |file: &str| {
            let s = std::fs::read_to_string(dev.join(file)).ok()?;
            u16::from_str_radix(s.trim().trim_start_matches("0x"), 16).ok()
        };
        // simpledrm and similar early framebuffers have no PCI IDs: not a GPU.
        let (Some(vendor), Some(device)) = (id("vendor"), id("device")) else {
            continue;
        };
        let driver = std::fs::read_link(dev.join("driver"))
            .ok()
            .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
            .unwrap_or_else(|| "no driver".into());
        let name = ids
            .as_deref()
            .and_then(|t| pci_name(t, vendor, device))
            .unwrap_or_else(|| format!("{} {vendor:04x}:{device:04x}", vendor_name(vendor)));
        gpus.push(format!("{name} ({driver})"));
    }
    gpus
}

/// Looks a PCI device up in a pci.ids file: vendor lines start at the left
/// ("10de  NVIDIA Corporation"), its devices follow indented by one tab
/// ("\t2f04  GB205 [GeForce RTX 5070]"). The vendor alone if the device
/// isn't listed (a card newer than the file).
#[cfg(target_os = "linux")]
fn pci_name(ids: &str, vendor: u16, device: u16) -> Option<String> {
    let v = format!("{vendor:04x}  ");
    let d = format!("\t{device:04x}  ");
    let mut lines = ids.lines().skip_while(|l| !l.starts_with(&v));
    let vendor_name = lines.next()?[v.len()..].trim().to_string();
    for line in lines {
        if !line.starts_with('\t') && !line.starts_with('#') && !line.is_empty() {
            break; // the next vendor
        }
        if let Some(name) = line.strip_prefix(&d) {
            return Some(format!("{vendor_name} {}", name.trim()));
        }
    }
    Some(vendor_name)
}

#[cfg(target_os = "linux")]
fn vendor_name(id: u16) -> &'static str {
    match id {
        0x10de => "NVIDIA",
        0x1002 => "AMD",
        0x8086 => "Intel",
        _ => "GPU",
    }
}

#[cfg(any(target_os = "linux", target_os = "android"))]
fn kernel() -> Option<String> {
    Some(std::fs::read_to_string("/proc/sys/kernel/osrelease").ok()?.trim().to_string())
}

/// MemTotal from /proc/meminfo.
#[cfg(any(target_os = "linux", target_os = "android"))]
fn total_ram_gb() -> Option<f64> {
    let text = std::fs::read_to_string("/proc/meminfo").ok()?;
    let kb: f64 = text
        .lines()
        .find_map(|l| l.strip_prefix("MemTotal:"))?
        .trim()
        .trim_end_matches("kB")
        .trim()
        .parse()
        .ok()?;
    Some(kb / 1024.0 / 1024.0)
}

// ---------------------------------------------------------------- Android

/// Android: system properties. Phones don't expose a GPU name to apps
/// without a graphics context, so the chip (SoC) and the GPU driver family
/// stand in for it ("SoC: QTI SM8550", "GPU driver: adreno").
#[cfg(target_os = "android")]
fn platform_facts(f: &mut Vec<(&'static str, String)>) {
    let prop = |k: &str| {
        let out = std::process::Command::new("getprop").arg(k).output().ok()?;
        let v = String::from_utf8_lossy(&out.stdout).trim().to_string();
        (!v.is_empty()).then_some(v)
    };
    if let Some(v) = prop("ro.build.version.release") {
        let sdk = prop("ro.build.version.sdk").map(|s| format!(" (API {s})")).unwrap_or_default();
        f.push(("OS", format!("Android {v}{sdk}")));
    }
    if let Some(k) = kernel() {
        f.push(("Kernel", k));
    }
    let both = |a: Option<String>, b: Option<String>| match (a, b) {
        (Some(a), Some(b)) => Some(format!("{a} {b}")),
        (a, b) => a.or(b),
    };
    if let Some(d) = both(prop("ro.product.manufacturer"), prop("ro.product.model")) {
        f.push(("Device", d));
    }
    // ro.soc.* is Android 12 and later; ro.board.platform before that.
    if let Some(soc) = both(prop("ro.soc.manufacturer"), prop("ro.soc.model")).or_else(|| prop("ro.board.platform")) {
        f.push(("SoC", soc));
    }
    if let Some(egl) = prop("ro.hardware.egl") {
        f.push(("GPU driver", egl));
    }
}

// ---------------------------------------------------------------- Windows

#[cfg(target_os = "windows")]
fn platform_facts(f: &mut Vec<(&'static str, String)>) {
    use winreg::{enums::HKEY_LOCAL_MACHINE, RegKey};
    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
    let text = |path: &str, name: &str| hklm.open_subkey(path).ok()?.get_value::<String, _>(name).ok();

    // "Windows 11 Pro 24H2 (build 26100)". ProductName still says "Windows
    // 10" on Windows 11; the build number tells them apart.
    let nt = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion";
    if let Some(mut name) = text(nt, "ProductName") {
        let build = text(nt, "CurrentBuild").unwrap_or_default();
        if build.parse::<u32>().is_ok_and(|b| b >= 22000) {
            name = name.replacen("Windows 10", "Windows 11", 1);
        }
        if let Some(v) = text(nt, "DisplayVersion") {
            name.push_str(&format!(" {v}"));
        }
        if !build.is_empty() {
            name.push_str(&format!(" (build {build})"));
        }
        f.push(("OS", name));
    }
    if let Some(cpu) = text(r"HARDWARE\DESCRIPTION\System\CentralProcessor\0", "ProcessorNameString") {
        f.push(("CPU", cpu.trim().to_string()));
    }
    // Display adapters: one numbered subkey (0000, 0001, …) per GPU in the
    // display device class, with the driver's name for it and its version.
    let class = r"SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}";
    if let Ok(key) = hklm.open_subkey(class) {
        for sub in key.enum_keys().flatten().filter(|k| k.bytes().all(|b| b.is_ascii_digit())) {
            let Ok(adapter) = key.open_subkey(&sub) else { continue };
            let Ok(name) = adapter.get_value::<String, _>("DriverDesc") else { continue };
            let version = adapter.get_value::<String, _>("DriverVersion").unwrap_or_default();
            // Remote Desktop and other virtual adapters have no real driver version.
            let gpu = if version.is_empty() { name } else { format!("{name} (driver {version})") };
            f.push(("GPU", gpu));
        }
    }
}

/// GlobalMemoryStatusEx from kernel32, which every Windows program links.
#[cfg(target_os = "windows")]
fn total_ram_gb() -> Option<f64> {
    #[repr(C)]
    struct MemoryStatusEx {
        length: u32,
        memory_load: u32,
        total_phys: u64,
        avail_phys: u64,
        total_page_file: u64,
        avail_page_file: u64,
        total_virtual: u64,
        avail_virtual: u64,
        avail_extended_virtual: u64,
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn GlobalMemoryStatusEx(buffer: *mut MemoryStatusEx) -> i32;
    }
    // SAFETY: the struct matches MEMORYSTATUSEX and `length` is set, as the API requires.
    let mut m: MemoryStatusEx = unsafe { std::mem::zeroed() };
    m.length = std::mem::size_of::<MemoryStatusEx>() as u32;
    let ok = unsafe { GlobalMemoryStatusEx(&mut m) } != 0;
    ok.then(|| m.total_phys as f64 / 1024.0 / 1024.0 / 1024.0)
}

// ---------------------------------------------------------------- others

#[cfg(not(any(target_os = "linux", target_os = "android", target_os = "windows")))]
fn platform_facts(_f: &mut Vec<(&'static str, String)>) {}

#[cfg(not(any(target_os = "linux", target_os = "android", target_os = "windows")))]
fn total_ram_gb() -> Option<f64> {
    None
}
