//! Types shared by the layout engine and the Windows adapter.

pub type AppResult<T> = Result<T, String>;

/// PID is retained with the HWND so stale/reused handles can be rejected.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct WindowId {
    pub handle: isize,
    pub pid: u32,
}

/// Outer window dimensions, including the native frame/titlebar.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Size {
    pub width: i32,
    pub height: i32,
}

impl Default for Size {
    fn default() -> Self {
        Self {
            width: 500,
            height: 300,
        }
    }
}

impl Size {
    pub fn validate(self) -> AppResult<()> {
        if !(100..=16_384).contains(&self.width)
            || !(100..=16_384).contains(&self.height)
        {
            return Err("Window width and height must each be 100..=16384 pixels".into());
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

impl Rect {
    /// Reject empty geometry and edges outside Win32's signed coordinates.
    /// Negative origins are valid for monitors left of/above the primary one.
    pub fn validate(self) -> AppResult<()> {
        if self.width <= 0 || self.height <= 0 {
            return Err("Rectangle width and height must be positive".into());
        }
        if self.x.checked_add(self.width).is_none() || self.y.checked_add(self.height).is_none() {
            return Err("Rectangle exceeds the supported screen coordinates".into());
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct WindowInfo {
    pub id: WindowId,
    pub title: String,
    pub rect: Rect,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Monitor {
    pub name: String,
    /// Work area in physical screen pixels; taskbars are excluded.
    pub work: Rect,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn size_limits_are_inclusive_and_reject_negative_input() {
        for size in [
            Size { width: 100, height: 100 },
            Size { width: 16_384, height: 16_384 },
        ] {
            assert!(size.validate().is_ok());
        }
        for size in [
            Size { width: -1, height: 300 },
            Size { width: 100, height: 99 },
            Size { width: 16_385, height: 100 },
        ] {
            assert!(size.validate().is_err());
        }
    }
}
