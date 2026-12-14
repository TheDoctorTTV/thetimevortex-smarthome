//! In-memory log shown on the Console tab (Debug), and saved by its Save button.
//! Never log local keys or the cloud secret.
//!
//! Masking happens at two levels:
//!
//! * **Stored** (`push` → `mask`): the home folder becomes `~`, and saved
//!   device, group and room names and IDs become `Device 3fa2` / `Group 07c1`
//!   / `Room 5b20` (a
//!   short hash of the ID, so the same device has the same label in every
//!   line and every run). Nothing can get these back, and nothing has to
//!   remember to mask them.
//! * **On screen** (`snapshot(false)`, the Console card): IPv4 addresses too,
//!   keeping only the last number (`x.x.x.53`).
//!
//! What's shared (Save, Copy all, Copy debug report) keeps the full local
//! IPs: it's meant to be sent privately, and IPs help find network problems.

use serde::Serialize;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};

// Generous: the app can run for days in the tray, and DEBUG lines add up.
const MAX_LINES: usize = 3000;

#[derive(Clone, Serialize)]
pub struct LogLine {
    pub time: String,
    pub level: &'static str,
    pub message: String,
}

static LOG: Mutex<VecDeque<LogLine>> = Mutex::new(VecDeque::new());

/// The day of the last line. Lines only carry the time, so a date line goes
/// in first and again whenever the day changes (the app may run for days).
static DAY: Mutex<String> = Mutex::new(String::new());

/// Settings → Debug → Verbose logging (`verbose_logging`). Read by `verbose!`.
static VERBOSE: AtomicBool = AtomicBool::new(false);

pub fn verbose() -> bool {
    VERBOSE.load(Ordering::Relaxed)
}

/// Text to replace in every line, and what with: saved names and IDs.
/// Longest first, so "Desk Lamp 2" goes before "Desk Lamp". It only grows
/// while the app runs, so a renamed or removed device stays masked.
static MASKS: Mutex<Vec<(String, String)>> = Mutex::new(Vec::new());

/// Call whenever the config is loaded or changed: picks up new names to mask
/// and the verbose switch.
pub fn sync(cfg: &crate::config::Config) {
    VERBOSE.store(cfg.settings.verbose_logging, Ordering::Relaxed);
    let mut masks = MASKS.lock().unwrap();
    let mut add = |text: &str, label: String| {
        let text = text.trim();
        // One-letter names would eat ordinary words; labels aren't masked again.
        if text.chars().count() >= 2 && !matches!(text, "Device" | "Group" | "Room") && !masks.iter().any(|(t, _)| t == text) {
            masks.push((text.to_string(), label));
        }
    };
    for d in &cfg.devices {
        add(&d.name, device_label(&d.id));
        add(&d.id, device_label(&d.id));
    }
    for g in &cfg.groups {
        add(&g.name, group_label(&g.id));
        add(&g.id, group_label(&g.id));
    }
    for r in &cfg.rooms {
        add(&r.name, room_label(&r.id));
        add(&r.id, room_label(&r.id));
    }
    masks.sort_by_key(|(t, _)| std::cmp::Reverse(t.len()));
}

/// How a device is named in the log: `Device 3fa2`, from its ID.
pub fn device_label(id: &str) -> String {
    format!("Device {:04x}", short_hash(id))
}

pub fn group_label(id: &str) -> String {
    format!("Group {:04x}", short_hash(id))
}

pub fn room_label(id: &str) -> String {
    format!("Room {:04x}", short_hash(id))
}

/// FNV-1a, folded to 16 bits: stable across runs and platforms.
fn short_hash(s: &str) -> u16 {
    let h = s.bytes().fold(0x811c_9dc5u32, |h, b| (h ^ b as u32).wrapping_mul(0x0100_0193));
    ((h >> 16) ^ h) as u16
}

/// Names, IDs and the home folder masked; IPs kept (see the top of this file).
pub fn mask(text: &str) -> String {
    let mut s = text.to_string();
    if let Some(home) = home_dir() {
        s = s.replace(home, "~");
    }
    for (t, label) in MASKS.lock().unwrap().iter() {
        s = replace_word(&s, t, label);
    }
    s
}

fn home_dir() -> Option<&'static str> {
    static HOME: OnceLock<Option<String>> = OnceLock::new();
    HOME.get_or_init(|| {
        let h = std::env::var("HOME").or_else(|_| std::env::var("USERPROFILE")).ok()?;
        let h = h.trim_end_matches(['/', '\\']).to_string();
        // "/" or "/data" would mask far too much (Android has no user home).
        (h.matches(['/', '\\']).count() >= 2).then_some(h)
    })
    .as_deref()
}

/// `word` replaced only where it stands on its own (not inside another word).
fn replace_word(s: &str, word: &str, with: &str) -> String {
    let is_word = |c: char| c.is_alphanumeric() || c == '_';
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    let mut before_rest: Option<char> = None;
    while let Some(i) = rest.find(word) {
        let before = rest[..i].chars().next_back().or(before_rest);
        let after = rest[i + word.len()..].chars().next();
        out.push_str(&rest[..i]);
        out.push_str(if before.is_some_and(is_word) || after.is_some_and(is_word) { word } else { with });
        before_rest = word.chars().next_back();
        rest = &rest[i + word.len()..];
    }
    out.push_str(rest);
    out
}

/// `10.0.0.53` → `x.x.x.53`, also inside `10.0.0.53:6668`. Only four numbers
/// of 0–255 count, so versions like `131.0.2903.112` are left alone.
pub fn mask_ipv4(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = String::with_capacity(s.len());
    let (mut i, mut copied) = (0, 0);
    while i < b.len() {
        let starts = b[i].is_ascii_digit() && (i == 0 || !(b[i - 1].is_ascii_digit() || b[i - 1] == b'.'));
        if let Some((end, last)) = starts.then(|| ipv4_at(b, i)).flatten() {
            out.push_str(&s[copied..i]);
            out.push_str("x.x.x.");
            out.push_str(&s[last..end]);
            (i, copied) = (end, end);
        } else {
            i += 1;
        }
    }
    out.push_str(&s[copied..]);
    out
}

/// An IPv4 address starting at `start`: where it ends and where its last number starts.
fn ipv4_at(b: &[u8], start: usize) -> Option<(usize, usize)> {
    let (mut i, mut last) = (start, start);
    for part in 0..4 {
        if part > 0 {
            if b.get(i) != Some(&b'.') {
                return None;
            }
            i += 1;
        }
        let from = i;
        while i < b.len() && b[i].is_ascii_digit() && i - from < 3 {
            i += 1;
        }
        if i == from || b.get(i).is_some_and(u8::is_ascii_digit) {
            return None;
        }
        let n: u32 = std::str::from_utf8(&b[from..i]).ok()?.parse().ok()?;
        if n > 255 {
            return None;
        }
        last = from;
    }
    // A fifth number means it's a version, not an address.
    if b.get(i) == Some(&b'.') && b.get(i + 1).is_some_and(u8::is_ascii_digit) {
        return None;
    }
    Some((i, last))
}

pub fn push(level: &'static str, message: String) {
    let message = mask(&message);
    let now = chrono::Local::now();
    let time = now.format("%H:%M:%S").to_string();
    let day = now.format("%A, %Y-%m-%d").to_string();
    let mut log = LOG.lock().unwrap();
    let mut last_day = DAY.lock().unwrap();
    if *last_day != day {
        add(&mut log, LogLine { time: time.clone(), level: "INFO", message: format!("── {day} ──") });
        *last_day = day;
    }
    add(&mut log, LogLine { time, level, message });
}

fn add(log: &mut VecDeque<LogLine>, line: LogLine) {
    #[cfg(debug_assertions)]
    eprintln!("{} {} {}", line.time, line.level, line.message);
    if log.len() >= MAX_LINES {
        log.pop_front();
    }
    log.push_back(line);
}

/// `shared`: false for the Console card (IPs masked too), true for Copy all
/// and the debug report (full local IPs).
pub fn snapshot(shared: bool) -> Vec<LogLine> {
    LOG.lock()
        .unwrap()
        .iter()
        .map(|l| LogLine { message: if shared { l.message.clone() } else { mask_ipv4(&l.message) }, ..l.clone() })
        .collect()
}

/// The whole log as plain text, one line each, as Save writes it (full IPs).
pub fn text() -> String {
    LOG.lock()
        .unwrap()
        .iter()
        .map(|l| format!("{} {:<7} {}\n", l.time, l.level, l.message))
        .collect()
}

pub fn clear() {
    LOG.lock().unwrap().clear();
    DAY.lock().unwrap().clear(); // so the next line starts with the date again
}

/// Routine detail: every device reply, window and tray events, page changes.
#[macro_export]
macro_rules! debug { ($($t:tt)*) => { $crate::logger::push("DEBUG", format!($($t)*)) } }
#[macro_export]
macro_rules! info { ($($t:tt)*) => { $crate::logger::push("INFO", format!($($t)*)) } }
#[macro_export]
macro_rules! warn { ($($t:tt)*) => { $crate::logger::push("WARN", format!($($t)*)) } }
#[macro_export]
macro_rules! error { ($($t:tt)*) => { $crate::logger::push("ERROR", format!($($t)*)) } }
/// Extra detail, only while Debug → Verbose logging is on. Nothing is even
/// formatted when it's off.
#[macro_export]
macro_rules! verbose {
    ($($t:tt)*) => { if $crate::logger::verbose() { $crate::logger::push("VERBOSE", format!($($t)*)) } }
}
