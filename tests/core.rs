mod support;

use std::fs;
use settab::{
    config::Config,
    layout::{arrange, Layout},
    logging::Logger,
    model::{Rect, Size, WindowId},
};
use support::TempDir;

#[test]
fn shipped_example_matches_runtime_defaults() {
    let example = Config::parse(include_str!("../settab.example.conf")).unwrap();
    assert_eq!(example, Config::default());
    example.validate().unwrap();
}

#[test]
fn configuration_accepts_windows_text_and_all_boundary_values() {
    let text = "\u{feff}# Windows text\r\nwidth=100\r\nheight=16384\r\ninterval_secs=86400\r\nrefresh_secs=3600\r\ncolumns=256\r\nmonitor=255\r\nalways_on_top=true\r\nfit_grid=false\r\n";
    let config = Config::parse(text).unwrap();
    assert_eq!(config.size, Size { width: 100, height: 16_384 });
    assert_eq!(config.monitor, 255);
    assert!(config.always_on_top);
    assert!(!config.fit_grid);
    let dir = TempDir::new();
    let path = dir.path().join("nested").join("cấu hình.conf");
    config.save(&path).unwrap();
    assert_eq!(Config::load(&path).unwrap(), config);
}

#[test]
fn malformed_config_reports_line_or_field_instead_of_silently_using_defaults() {
    for (input, expected) in [
        ("# comment\nwidth", "line 2"),
        ("width=500\nwidth=600", "duplicate key width"),
        ("# comment\nwidht=500", "line 2: unknown key"),
        ("height=no", "invalid number for height"),
        ("interval_secs=-1", "invalid number for interval_secs"),
        ("columns=0", "columns must be"),
        ("monitor=256", "monitor must be"),
        ("always_on_top=True", "always_on_top must be true or false"),
        ("fit_grid=yes", "fit_grid must be true or false"),
        ("width=500 # inline comments unsupported", "invalid number for width"),
        ("width=500\u{feff}", "invalid number for width"),
        ("height=99", "width and height must"),
    ] {
        let error = Config::parse(input).unwrap_err();
        assert!(error.contains(expected), "{input:?}: {error}");
    }
}

#[test]
fn config_rejects_invalid_utf8_directories_and_oversized_input() {
    let dir = TempDir::new();
    let path = dir.path().join("bad.conf");
    fs::write(&path, [0xff, 0xfe]).unwrap();
    assert!(Config::load(&path).unwrap_err().contains("UTF-8"));
    assert!(Config::load(dir.path()).unwrap_err().contains("must be a file"));
    let exact_limit = format!("#{}", "x".repeat(65_535));
    assert_eq!(Config::parse(&exact_limit).unwrap(), Config::default());
    assert!(Config::parse(&(exact_limit + "x")).is_err());
    fs::write(&path, vec![b'#'; 65_537]).unwrap();
    assert!(Config::load(&path).unwrap_err().contains("64 KiB"));
}

#[test]
fn config_save_replaces_existing_data_and_never_truncates_on_validation_failure() {
    let dir = TempDir::new();
    let path = dir.path().join("settab.conf");
    let mut config = Config::default();
    config.save(&path).unwrap();
    config.size = Size { width: 800, height: 450 };
    config.always_on_top = true;
    config.save(&path).unwrap();
    assert_eq!(Config::load(&path).unwrap(), config);
    let previous = fs::read(&path).unwrap();
    config.refresh_secs = 0;
    assert!(config.save(&path).is_err());
    assert_eq!(fs::read(&path).unwrap(), previous);
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
}

#[test]
fn failed_replacement_cleans_temporary_file() {
    let dir = TempDir::new();
    let destination = dir.path().join("occupied.conf");
    fs::create_dir(&destination).unwrap();
    fs::write(destination.join("keep.txt"), "preserve me").unwrap();
    assert!(Config::default().save(&destination).is_err());
    assert_eq!(fs::read_to_string(destination.join("keep.txt")).unwrap(), "preserve me");
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
}

#[test]
fn every_successful_layout_stays_inside_monitor_and_grids_never_overlap() {
    for area in [
        Rect { x: -1920, y: -1080, width: 1920, height: 1080 },
        Rect { x: 2400, y: 180, width: 2560, height: 1440 },
        Rect { x: i32::MIN, y: i32::MIN, width: 1500, height: 1000 },
    ] {
        for size in [Size::default(), Size { width: 100, height: 100 }, Size { width: 700, height: 500 }] {
            for count in 0..=12 {
                for columns in 1..=8 {
                    for kind in [Layout::Grid, Layout::Cascade] {
                        let Ok(rects) = arrange(count, size, area, columns, kind) else { continue };
                        assert_eq!(rects.len(), count);
                        for (index, rect) in rects.iter().enumerate() {
                            rect.validate().unwrap();
                            assert_eq!((rect.width, rect.height), (size.width, size.height));
                            assert!(rect.x >= area.x);
                            assert!(rect.y >= area.y);
                            assert!(rect.x + rect.width <= area.x + area.width);
                            assert!(rect.y + rect.height <= area.y + area.height);
                            if kind == Layout::Grid {
                                for other in &rects[..index] {
                                    assert!(
                                        rect.x + rect.width <= other.x
                                        || other.x + other.width <= rect.x
                                        || rect.y + rect.height <= other.y
                                        || other.y + other.height <= rect.y
                                    );
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn layout_handles_capacity_and_invalid_geometry_without_overflow() {
    let area = Rect { x: 0, y: 0, width: 500, height: 300 };
    let rects = arrange(10_000, Size::default(), area, 0, Layout::Cascade).unwrap();
    assert_eq!(rects.len(), 10_000);
    assert!(rects.iter().all(|rect| *rect == rects[0]));
    assert!(arrange(10_001, Size::default(), area, 1, Layout::Cascade).is_err());
    assert!(arrange(2, Size::default(), area, 1, Layout::Grid).is_err());
    for invalid in [
        Rect { width: 0, ..area },
        Rect { height: -1, ..area },
        Rect { x: i32::MAX, ..area },
        Rect { y: i32::MAX, ..area },
    ] {
        assert!(invalid.validate().is_err());
        assert!(arrange(1, Size::default(), invalid, 1, Layout::Grid).is_err());
    }
}

#[test]
fn window_identity_includes_pid_to_distinguish_reused_native_handles() {
    let mut identities = std::collections::HashSet::new();
    assert!(identities.insert(WindowId { handle: 42, pid: 100 }));
    assert!(identities.insert(WindowId { handle: 42, pid: 101 }));
    assert!(!identities.insert(WindowId { handle: 42, pid: 100 }));
}

#[test]
fn logs_append_unicode_and_escape_controls_without_ambiguous_backslashes() {
    let dir = TempDir::new();
    let path = dir.path().join("logs").join("settab.log");
    {
        let mut logger = Logger::new(&path).unwrap();
        logger.log("INFO", "Đã sắp xếp 4 cửa sổ").unwrap();
        logger.log("ERROR\nforged", "literal\\n then newline\n\r\t\0\u{1b}").unwrap();
    }
    Logger::new(&path).unwrap().log("INFO", "restored").unwrap();
    let text = fs::read_to_string(&path).unwrap();
    assert_eq!(text.lines().count(), 3);
    assert!(text.contains("[INFO] Đã sắp xếp 4 cửa sổ"));
    assert!(text.contains("[ERROR\\nforged] literal\\\\n then newline\\n\\r\\t\\u{0}\\u{1b}"));
    assert!(text.ends_with("[INFO] restored\n"));
    assert!(Logger::new(dir.path()).is_err());
}
