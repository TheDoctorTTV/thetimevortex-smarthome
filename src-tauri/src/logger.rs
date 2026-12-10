//! In-memory log shown on the Console tab (Debug), and saved by its Save button.
//! Never log local keys or the cloud secret.

use serde::Serialize;
use std::collections::VecDeque;
use std::sync::Mutex;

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

pub fn push(level: &'static str, message: String) {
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

pub fn snapshot() -> Vec<LogLine> {
    LOG.lock().unwrap().iter().cloned().collect()
}

/// The whole log as plain text, one line each, as Copy all and Save write it.
pub fn text() -> String {
    LOG.lock()
        .unwrap()
        .iter()
        .map(|l| format!("{} {:<5} {}\n", l.time, l.level, l.message))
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
