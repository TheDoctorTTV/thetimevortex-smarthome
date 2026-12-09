//! In-memory log shown on the Console tab.

use serde::Serialize;
use std::collections::VecDeque;
use std::sync::Mutex;

const MAX_LINES: usize = 500;

#[derive(Clone, Serialize)]
pub struct LogLine {
    pub time: String,
    pub level: &'static str,
    pub message: String,
}

static LOG: Mutex<VecDeque<LogLine>> = Mutex::new(VecDeque::new());

pub fn push(level: &'static str, message: String) {
    let line = LogLine {
        time: chrono::Local::now().format("%H:%M:%S").to_string(),
        level,
        message,
    };
    #[cfg(debug_assertions)]
    eprintln!("{} {} {}", line.time, line.level, line.message);
    let mut log = LOG.lock().unwrap();
    if log.len() >= MAX_LINES {
        log.pop_front();
    }
    log.push_back(line);
}

pub fn snapshot() -> Vec<LogLine> {
    LOG.lock().unwrap().iter().cloned().collect()
}

pub fn clear() {
    LOG.lock().unwrap().clear();
}

#[macro_export]
macro_rules! info { ($($t:tt)*) => { $crate::logger::push("INFO", format!($($t)*)) } }
#[macro_export]
macro_rules! warn { ($($t:tt)*) => { $crate::logger::push("WARN", format!($($t)*)) } }
#[macro_export]
macro_rules! error { ($($t:tt)*) => { $crate::logger::push("ERROR", format!($($t)*)) } }
