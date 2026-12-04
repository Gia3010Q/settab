//! A small, strict UTF-8 `key=value` format, requiring no serialization runtime.
//! Blank lines and whole-line `#` comments are supported. Missing keys retain
//! defaults; duplicate/unknown keys, invalid values, and oversized files fail.

use std::{
    collections::HashSet,
    env, fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

use crate::model::{AppResult, Size};

const MAX_CONFIG_BYTES: u64 = 65_536;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Config {
    pub size: Size,
    pub interval_secs: u64,
    pub refresh_secs: u64,
    pub columns: usize,
    pub monitor: usize,
    pub always_on_top: bool,
    /// Grid Rows shrinks width/height (same aspect ratio) when the grid would not fit.
    pub fit_grid: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            size: Size::default(),
            interval_secs: 5,
            refresh_secs: 3,
            columns: 2,
            monitor: 0,
            always_on_top: false,
            fit_grid: true,
        }
    }
}

impl Config {
    pub fn validate(&self) -> AppResult<()> {
        self.size.validate()?;
        if !(1..=86_400).contains(&self.interval_secs) {
            return Err("interval_secs must be 1..=86400".into());
        }
        if !(1..=3600).contains(&self.refresh_secs) {
            return Err("refresh_secs must be 1..=3600".into());
        }
        if !(1..=256).contains(&self.columns) {
            return Err("columns must be 1..=256".into());
        }
        if self.monitor > 255 {
            return Err("monitor must be a zero-based index in 0..=255".into());
        }
        Ok(())
    }

    pub fn load(path: &Path) -> AppResult<Self> {
        let metadata = match fs::metadata(path) {
            Ok(value) => value,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(error) => return Err(format!("Cannot inspect {}: {error}", path.display())),
        };
        if !metadata.is_file() || metadata.len() > MAX_CONFIG_BYTES {
            return Err(format!("{} must be a file of at most 64 KiB", path.display()));
        }
        // Bound the read as well: the file could grow between metadata() and
        // read_to_string(), even though the original length was acceptable.
        let file = fs::File::open(path)
            .map_err(|error| format!("Cannot open {}: {error}", path.display()))?;
        let mut data = String::new();
        file.take(MAX_CONFIG_BYTES + 1).read_to_string(&mut data)
            .map_err(|error| format!("Cannot read {} as UTF-8: {error}", path.display()))?;
        Self::parse(&data).map_err(|error| format!("Invalid config {}: {error}", path.display()))
    }

    /// Parse the same strict, bounded UTF-8 format used by [`Self::load`].
    /// A UTF-8 BOM from Windows text editors is accepted at the start only.
    pub fn parse(data: &str) -> AppResult<Self> {
        if data.len() as u64 > MAX_CONFIG_BYTES {
            return Err("Configuration must be at most 64 KiB".into());
        }
        let data = data.strip_prefix('\u{feff}').unwrap_or(data);
        let mut config = Self::default();
        let mut seen = HashSet::new();
        for (index, line) in data.lines().enumerate() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let (key, value) = line.split_once('=')
                .ok_or_else(|| format!("line {}: expected key=value", index + 1))?;
            let key = key.trim();
            let value = value.trim();
            if !seen.insert(key) {
                return Err(format!("line {}: duplicate key {key}", index + 1));
            }
            macro_rules! number {
                () => {
                    value.parse().map_err(|_| format!("line {}: invalid number for {key}", index + 1))?
                };
            }
            match key {
                "width" => config.size.width = number!(),
                "height" => config.size.height = number!(),
                "interval_secs" => config.interval_secs = number!(),
                "refresh_secs" => config.refresh_secs = number!(),
                "columns" => config.columns = number!(),
                "monitor" => config.monitor = number!(),
                "always_on_top" | "fit_grid" => {
                    let flag = match value {
                        "true" => true,
                        "false" => false,
                        _ => return Err(format!("line {}: {key} must be true or false", index + 1)),
                    };
                    if key == "always_on_top" { config.always_on_top = flag } else { config.fit_grid = flag }
                }
                _ => return Err(format!("line {}: unknown key {key:?}", index + 1)),
            }
        }
        config.validate()?;
        Ok(config)
    }

    /// Write a sibling temporary file, flush it, then rename it into place.
    /// A failed write does not truncate the previous configuration.
    pub fn save(&self, path: &Path) -> AppResult<()> {
        self.validate()?;
        if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
            fs::create_dir_all(parent)
                .map_err(|error| format!("Cannot create {}: {error}", parent.display()))?;
        }
        let stamp = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos();
        let mut temporary_name = path.as_os_str().to_os_string();
        temporary_name.push(format!(".{}.{}.tmp", std::process::id(), stamp));
        let temporary = PathBuf::from(temporary_name);
        let mut created = false;
        let result = (|| -> AppResult<()> {
            let mut file = fs::OpenOptions::new().write(true).create_new(true).open(&temporary)
                .map_err(|error| format!("Cannot create {}: {error}", temporary.display()))?;
            created = true;
            write!(file,
                "# SetTab configuration; dimensions are outer window pixels.\n\
                 # monitor is a zero-based index in the current monitor list.\n\
                 width={}\nheight={}\ninterval_secs={}\nrefresh_secs={}\n\
                 columns={}\nmonitor={}\nalways_on_top={}\nfit_grid={}\n",
                self.size.width, self.size.height, self.interval_secs, self.refresh_secs,
                self.columns, self.monitor, self.always_on_top, self.fit_grid
            ).map_err(|error| format!("Cannot write {}: {error}", temporary.display()))?;
            file.sync_all().map_err(|error| format!("Cannot flush {}: {error}", temporary.display()))?;
            drop(file);
            fs::rename(&temporary, path)
                .map_err(|error| format!("Cannot replace {}: {error}", path.display()))?;
            Ok(())
        })();
        if result.is_err() && created {
            let _ = fs::remove_file(&temporary);
        }
        result
    }
}

pub fn default_path() -> PathBuf {
    #[cfg(target_os = "windows")]
    {
        if let Some(base) = env::var_os("LOCALAPPDATA").filter(|value| !value.is_empty()) {
            return PathBuf::from(base).join("SetTab").join("settab.conf");
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        if let Some(base) = env::var_os("XDG_CONFIG_HOME").filter(|value| !value.is_empty()) {
            let base = PathBuf::from(base);
            if base.is_absolute() {
                return base.join("settab").join("settab.conf");
            }
        }
        if let Some(base) = env::var_os("HOME").filter(|value| !value.is_empty()) {
            return PathBuf::from(base).join(".config").join("settab").join("settab.conf");
        }
    }
    PathBuf::from("settab.conf")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    static NEXT: AtomicU64 = AtomicU64::new(0);
    fn temp_dir() -> PathBuf {
        let stamp = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let path = env::temp_dir().join(format!(
            "settab-config-test-{}-{stamp}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&path).unwrap();
        path
    }

    #[test]
    fn partial_configuration_keeps_defaults() {
        let config = Config::parse("# comment\n width = 800\nheight=450\n").unwrap();
        assert_eq!(config.size, Size { width: 800, height: 450 });
        assert_eq!(config.interval_secs, 5);
    }

    #[test]
    fn malformed_configuration_reports_actionable_errors() {
        for text in [
            "unknown=1", "width=500\nwidth=600", "width=words", "width=99",
            "interval_secs=0", "refresh_secs=3601", "columns=0", "monitor=256",
            "always_on_top=yes", "height", "width=2147483648",
        ] {
            assert!(Config::parse(text).is_err(), "Accepted {text:?}");
        }
    }

    #[test]
    fn missing_file_round_trip_and_replacement() {
        let dir = temp_dir();
        let path = dir.join("nested").join("settab.conf");
        assert_eq!(Config::load(&path).unwrap(), Config::default());
        let mut config = Config {
            size: Size { width: 1280, height: 720 },
            monitor: 1,
            always_on_top: true,
            ..Config::default()
        };
        config.save(&path).unwrap();
        assert_eq!(Config::load(&path).unwrap(), config);
        config.columns = 3;
        config.save(&path).unwrap();
        assert_eq!(Config::load(&path).unwrap(), config);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn invalid_save_preserves_existing_file_and_oversized_input_fails() {
        let dir = temp_dir();
        let path = dir.join("settab.conf");
        let mut config = Config::default();
        config.save(&path).unwrap();
        let original = fs::read(&path).unwrap();
        config.interval_secs = 0;
        assert!(config.save(&path).is_err());
        assert_eq!(fs::read(&path).unwrap(), original);
        fs::write(&path, vec![b'#'; MAX_CONFIG_BYTES as usize + 1]).unwrap();
        assert!(Config::load(&path).is_err());
        fs::remove_dir_all(dir).unwrap();
    }
}
