//! Embeds the original logo, application manifest and version info into
//! settab.exe when building for Windows. Other targets are unaffected.
//!
//! GNU targets use `windres` (override with `WINDRES`), MSVC targets use `rc.exe`
//! (override with `RC`). A missing tool only produces a warning, because the GUI
//! falls back to the system icon; set `SETTAB_REQUIRE_RESOURCES=1` to make it fatal.
use std::env;
use std::path::{Path, PathBuf};
use std::process::Command;

fn main() {
    for file in ["resources/settab.rc", "resources/settab.ico", "resources/settab.manifest"] {
        println!("cargo:rerun-if-changed={file}");
    }
    for var in ["WINDRES", "RC", "SETTAB_REQUIRE_RESOURCES"] {
        println!("cargo:rerun-if-env-changed={var}");
    }
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let resources = manifest_dir.join("resources");
    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));
    let msvc = env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc");
    let result = if msvc { compile_msvc(&resources, &out_dir) } else { compile_gnu(&resources, &out_dir) };
    match result {
        Ok(object) => println!("cargo:rustc-link-arg-bins={}", object.display()),
        Err(error) => {
            if env::var_os("SETTAB_REQUIRE_RESOURCES").is_some_and(|v| v == "1") {
                panic!("Windows resources could not be compiled: {error}");
            }
            println!("cargo:warning=Windows resources (icon/manifest) not embedded: {error}");
        }
    }
}

fn run(mut command: Command, tool: &str) -> Result<(), String> {
    let output = command.output().map_err(|e| format!("cannot start {tool}: {e}"))?;
    if output.status.success() {
        Ok(())
    } else {
        Err(format!("{tool} failed ({}): {}", output.status, String::from_utf8_lossy(&output.stderr).trim()))
    }
}

fn compile_gnu(resources: &Path, out_dir: &Path) -> Result<PathBuf, String> {
    let object = out_dir.join("settab_resources.o");
    let mut candidates = Vec::new();
    if let Some(tool) = env::var_os("WINDRES") {
        candidates.push(PathBuf::from(tool));
    } else {
        let arch = env::var("CARGO_CFG_TARGET_ARCH").unwrap_or_default();
        let prefix = if arch == "x86" { "i686" } else { arch.as_str() };
        candidates.push(PathBuf::from(format!("{prefix}-w64-mingw32-windres")));
        candidates.push(PathBuf::from("windres"));
    }
    let mut errors = Vec::new();
    for tool in candidates {
        let mut command = Command::new(&tool);
        command
            .current_dir(resources)
            .arg("--input-format=rc")
            .arg("--output-format=coff")
            .arg("--codepage=65001")
            .arg("--include-dir")
            .arg(resources)
            .arg("-i")
            .arg(resources.join("settab.rc"))
            .arg("-o")
            .arg(&object);
        match run(command, &tool.display().to_string()) {
            Ok(()) => return Ok(object),
            Err(e) => errors.push(e),
        }
    }
    Err(errors.join("; "))
}

fn compile_msvc(resources: &Path, out_dir: &Path) -> Result<PathBuf, String> {
    let res = out_dir.join("settab_resources.res");
    let tool = env::var_os("RC").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("rc.exe"));
    let mut command = Command::new(&tool);
    command
        .current_dir(resources)
        .arg("/nologo")
        .arg("/c65001")
        .arg("/fo")
        .arg(&res)
        .arg(resources.join("settab.rc"));
    run(command, &tool.display().to_string()).map(|()| res)
}
