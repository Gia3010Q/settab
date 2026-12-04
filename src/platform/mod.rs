#[cfg(target_os = "windows")]
mod windows;
#[cfg(target_os = "windows")]
pub use windows::NativeBackend;

/// Native window operations require Windows; Linux builds expose portable core only.
#[cfg(not(target_os = "windows"))]
pub fn unsupported() -> crate::model::AppResult<()> {
    Err("Window management requires Windows. Use --demo or --check-config on this platform.".into())
}
