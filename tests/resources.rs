//! Windows resource files (icon, manifest, version info) embedded by build.rs.
//! These checks run on every host; the windres check runs when MinGW is installed.
use std::path::{Path, PathBuf};
use std::process::Command;

fn resources() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("resources")
}

#[test]
fn logo_icon_is_a_valid_multi_size_ico_with_the_original_bytes() {
    let icon = std::fs::read(resources().join("settab.ico")).unwrap();
    let original = std::fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("artifacts/gia_logo.ico")).unwrap();
    assert_eq!(icon, original, "embedded icon must be the extracted original logo");
    assert_eq!(&icon[..4], &[0, 0, 1, 0], "ICO header");
    let count = u16::from_le_bytes([icon[4], icon[5]]) as usize;
    assert!(count >= 2);
    let mut sizes = Vec::new();
    for index in 0..count {
        let entry = &icon[6 + 16 * index..22 + 16 * index];
        let size = u32::from_le_bytes(entry[8..12].try_into().unwrap()) as usize;
        let offset = u32::from_le_bytes(entry[12..16].try_into().unwrap()) as usize;
        assert!(offset + size <= icon.len(), "entry {index} points outside the file");
        sizes.push(if entry[0] == 0 { 256 } else { entry[0] as u32 });
    }
    for needed in [16, 32, 256] {
        assert!(sizes.contains(&needed), "missing {needed}px icon: {sizes:?}");
    }
}

#[test]
fn manifest_is_well_formed_and_keeps_documented_privilege_and_dpi_choices() {
    let text = std::fs::read_to_string(resources().join("settab.manifest")).unwrap();
    assert!(text.starts_with("<?xml"));
    // Minimal well-formedness: every opened element is closed in order.
    let mut stack: Vec<String> = Vec::new();
    let mut rest = text.as_str();
    while let Some(start) = rest.find('<') {
        let end = rest[start..].find('>').expect("unterminated tag") + start;
        let tag = &rest[start + 1..end];
        rest = &rest[end + 1..];
        if tag.starts_with('?') || tag.starts_with('!') || tag.ends_with('/') { continue; }
        let name = tag.trim_start_matches('/').split_whitespace().next().unwrap().to_string();
        if tag.starts_with('/') {
            assert_eq!(stack.pop().as_deref(), Some(name.as_str()), "mismatched </{name}>");
        } else {
            stack.push(name);
        }
    }
    assert!(stack.is_empty(), "unclosed elements: {stack:?}");
    assert!(text.contains(r#"level="asInvoker""#), "README documents no automatic elevation");
    assert!(!text.contains("requireAdministrator"));
    assert!(text.contains("PerMonitorV2"));
    assert!(text.contains("Microsoft.Windows.Common-Controls"));
}

#[test]
fn resource_script_references_files_that_exist_and_the_ids_ui_loads() {
    let script = std::fs::read_to_string(resources().join("settab.rc")).unwrap();
    for (line, file) in [("1 ICON", "settab.ico"), ("1 24", "settab.manifest")] {
        assert!(script.contains(&format!("{line} \"{file}\"")), "missing `{line} \"{file}\"`");
        assert!(resources().join(file).is_file());
    }
    let ui = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("src/ui.rs")).unwrap();
    assert!(ui.contains("LoadIconW(instance, 1usize"), "GUI must load icon resource 1");
}

#[test]
fn windres_compiles_the_resource_script_when_mingw_is_available() {
    let tool = std::env::var("WINDRES").unwrap_or_else(|_| "x86_64-w64-mingw32-windres".into());
    let output = std::env::temp_dir().join(format!("settab-res-{}.o", std::process::id()));
    let result = Command::new(&tool)
        .current_dir(resources())
        .args(["--input-format=rc", "--output-format=coff", "--codepage=65001", "--include-dir"])
        .arg(resources())
        .arg("-i").arg(resources().join("settab.rc"))
        .arg("-o").arg(&output)
        .output();
    let Ok(result) = result else {
        eprintln!("skipped: {tool} is not installed");
        return;
    };
    assert!(result.status.success(), "{}", String::from_utf8_lossy(&result.stderr));
    let object = std::fs::read(&output).unwrap();
    let _ = std::fs::remove_file(&output);
    assert!(object.len() > 100_000, "icon payload missing from COFF object");
    assert!(object.windows(5).any(|w| w == b".rsrc"), "COFF object has no .rsrc section");
}
