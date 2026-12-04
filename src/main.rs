#![cfg_attr(all(target_os = "windows", not(debug_assertions)), windows_subsystem = "windows")]

use settab::{config::{self, Config}, layout::{arrange, Layout}, model::{AppResult, Rect}};
use std::path::PathBuf;
mod ui;

fn main() {
    let mut gui_mode = false;
    if let Err(error) = run(&mut gui_mode) {
        eprintln!("SetTab: {error}");
        #[cfg(target_os = "windows")]
        if gui_mode {
            ui::show_error(&error);
        }
        std::process::exit(1);
    }
}

fn run(gui_mode: &mut bool) -> AppResult<()> {
    let mut path = config::default_path();
    let mut mode = None;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--config" => path = PathBuf::from(args.next().ok_or("--config requires a path")?),
            "--demo" | "--check-config" => {
                if mode.is_some() { return Err("Choose one mode: --demo or --check-config".into()); }
                mode = Some(arg);
            }
            "--help" | "-h" => {
                println!("SetTab: Windows Roblox window manager\n\nsettab [--config PATH]\nsettab --demo [--config PATH]\nsettab --check-config [--config PATH]\n\n--demo prints a four-window layout plan without changing any window.\nWindows GUI starts when no mode is specified. See README.md.");
                return Ok(());
            }
            _ => return Err(format!("Unknown argument: {arg}. Use --help.")),
        }
    }
    // Parse errors and portable CLI modes must never open a blocking dialog.
    *gui_mode = mode.is_none();
    let settings = Config::load(&path)?;
    settings.validate()?;
    match mode.as_deref() {
        Some("--check-config") => {
            println!("Configuration valid: {}\n{settings:#?}", path.display());
            Ok(())
        }
        Some("--demo") => {
            let area = Rect { x: 0, y: 0, width: 1920, height: 1040 };
            println!("Demo only; hypothetical 1920x1040 monitor work area. Dimensions include the native window frame.");
            for kind in [Layout::Cascade, Layout::Grid] {
                println!("{kind:?}:");
                for (index, rect) in arrange(4, settings.size, area, settings.columns, kind)?.iter().enumerate() {
                    println!("  {}: {rect:?}", index + 1);
                }
            }
            Ok(())
        }
        _ => {
            ui::run(path)
        }
    }
}
