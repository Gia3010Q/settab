//! Append-only logging with no global logger or background thread.

use std::{
    fs::{self, File, OpenOptions},
    io::Write,
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};

use crate::model::AppResult;

#[derive(Debug)]
pub struct Logger {
    file: File,
}

impl Logger {
    pub fn new(path: &Path) -> AppResult<Self> {
        if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
            fs::create_dir_all(parent)
                .map_err(|error| format!("Cannot create log directory {}: {error}", parent.display()))?;
        }
        let file = OpenOptions::new().create(true).append(true).open(path)
            .map_err(|error| format!("Cannot open log {}: {error}", path.display()))?;
        Ok(Self { file })
    }

    /// Timestamp is UTC Unix seconds plus milliseconds. Backslashes and control
    /// characters are escaped so one event occupies one unambiguous text line.
    /// Write failures propagate to the caller.
    pub fn log(&mut self, level: &str, message: &str) -> AppResult<()> {
        let timestamp = SystemTime::now().duration_since(UNIX_EPOCH)
            .map_err(|error| format!("Cannot timestamp log entry: {error}"))?;
        writeln!(self.file, "{}.{:03} [{}] {}", timestamp.as_secs(), timestamp.subsec_millis(),
            escape_field(level), escape_field(message))
            .map_err(|error| format!("Cannot write log entry: {error}"))?;
        self.file.flush().map_err(|error| format!("Cannot flush log: {error}"))
    }
}

fn escape_field(value: &str) -> String {
    let mut escaped = String::with_capacity(value.len());
    for ch in value.chars() {
        match ch {
            '\\' => escaped.push_str("\\\\"),
            '\r' => escaped.push_str("\\r"),
            '\n' => escaped.push_str("\\n"),
            '\t' => escaped.push_str("\\t"),
            ch if ch.is_control() => escaped.extend(ch.escape_default()),
            ch => escaped.push(ch),
        }
    }
    escaped
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn appends_and_escapes_line_breaks() {
        let stamp = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let path = std::env::temp_dir().join(format!("settab-log-test-{}-{stamp}.log", std::process::id()));
        {
            let mut log = Logger::new(&path).unwrap();
            log.log("INFO", "first\nsecond\rthird").unwrap();
        }
        {
            let mut log = Logger::new(&path).unwrap();
            log.log("ERROR", "another event").unwrap();
        }
        let text = fs::read_to_string(&path).unwrap();
        assert_eq!(text.lines().count(), 2);
        assert!(text.contains("[INFO] first\\nsecond\\rthird"));
        assert!(text.contains("[ERROR] another event"));
        fs::remove_file(path).unwrap();
    }
}
