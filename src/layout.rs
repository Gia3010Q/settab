//! Pure placement calculations; no platform APIs or GUI thread access.

use crate::model::{AppResult, Rect, Size};

const MAX_WINDOWS: usize = 10_000;
const CASCADE_STEP: i64 = 30;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Layout {
    Cascade,
    Grid,
}

/// Return outer window rectangles, including the native window frame.
/// Grid refuses to overflow; cascade deliberately overlaps
/// and wraps back to the first position when its last visible slot is used.
pub fn arrange(
    count: usize,
    size: Size,
    area: Rect,
    columns: usize,
    kind: Layout,
) -> AppResult<Vec<Rect>> {
    size.validate()?;
    if count > MAX_WINDOWS {
        return Err(format!("Refusing to arrange more than {MAX_WINDOWS} windows"));
    }
    // Native APIs take i32 coordinates. Check monitor edges before casting any
    // calculated coordinate back from the wider arithmetic below.
    area.validate().map_err(|error| format!("Invalid monitor work area: {error}"))?;
    if kind == Layout::Grid && columns == 0 {
        return Err("Grid columns must be at least 1".into());
    }
    if count == 0 {
        return Ok(Vec::new());
    }
    let width = i64::from(size.width);
    let total_height = i64::from(size.height);
    let available_width = i64::from(area.width);
    let available_height = i64::from(area.height);
    if width > available_width || total_height > available_height {
        return Err(format!(
            "A {}x{} window does not fit the {}x{} work area",
            size.width, size.height, area.width, area.height
        ));
    }
    let (cols, slots) = match kind {
        Layout::Grid => {
            let cols = columns.min(count);
            let rows = count / cols + usize::from(count % cols != 0);
            if cols as i64 > available_width / width
                || rows as i64 > available_height / total_height
            {
                return Err(format!(
                    "Grid with {cols} columns and {rows} rows does not fit; reduce the size or use cascade"
                ));
            }
            (cols, 0)
        }
        Layout::Cascade => {
            let slots = ((available_width - width) / CASCADE_STEP)
                .min((available_height - total_height) / CASCADE_STEP)
                + 1;
            (0, slots as usize)
        }
    };
    let mut result = Vec::new();
    result.try_reserve_exact(count).map_err(|e| format!("Cannot allocate layout: {e}"))?;
    for index in 0..count {
        let (dx, dy) = match kind {
            Layout::Grid => ((index % cols) as i64 * width, (index / cols) as i64 * total_height),
            Layout::Cascade => {
                let offset = (index % slots) as i64 * CASCADE_STEP;
                (offset, offset)
            }
        };
        result.push(Rect {
            x: (i64::from(area.x) + dx) as i32,
            y: (i64::from(area.y) + dy) as i32,
            width: size.width,
            height: size.height,
        });
    }
    Ok(result)
}

/// Outer size that lets `count` windows in `columns` columns exactly fill
/// `area` (Grid Rows with "Tự vừa màn hình"). Unused columns are not counted,
/// so 2 windows with 3 columns become two half-width windows.
pub fn fit_grid_size(count: usize, columns: usize, area: Rect) -> AppResult<Size> {
    area.validate().map_err(|error| format!("Invalid monitor work area: {error}"))?;
    if columns == 0 {
        return Err("Grid columns must be at least 1".into());
    }
    if count == 0 || count > MAX_WINDOWS {
        return Err(format!("Grid needs 1..={MAX_WINDOWS} windows"));
    }
    let cols = columns.min(count);
    let rows = count.div_ceil(cols);
    let width = (i64::from(area.width) / cols as i64).min(16_384) as i32;
    let height = (i64::from(area.height) / rows as i64).min(16_384) as i32;
    let size = Size { width, height };
    size.validate().map_err(|_| {
        format!("{count} cửa sổ với {cols} cột không vừa màn hình {}×{} (mỗi ô phải ≥ 100×100); hãy giảm số cửa sổ hoặc đổi số cột",
            area.width, area.height)
    })?;
    Ok(size)
}

/// Size used by Grid Rows: the user's `wanted` size, shrunk proportionally
/// (aspect ratio kept) only when the grid would not fit `area`. Never enlarges.
/// With `shrink == false` the wanted size is returned unchanged and
/// [`arrange`] reports an overflow instead.
pub fn grid_size(count: usize, columns: usize, area: Rect, wanted: Size, shrink: bool) -> AppResult<Size> {
    wanted.validate()?;
    if !shrink {
        return Ok(wanted);
    }
    let cell = fit_grid_size(count, columns, area)?;
    if wanted.width <= cell.width && wanted.height <= cell.height {
        return Ok(wanted);
    }
    // scale = min(cell.w / wanted.w, cell.h / wanted.h), computed exactly in integers.
    let (w, h) = (i64::from(wanted.width), i64::from(wanted.height));
    let (cw, ch) = (i64::from(cell.width), i64::from(cell.height));
    let size = if cw * h <= ch * w {
        Size { width: cw as i32, height: (h * cw / w) as i32 }
    } else {
        Size { width: (w * ch / h) as i32, height: ch as i32 }
    };
    size.validate().map_err(|_| {
        format!("Thu nhỏ {}×{} cho {count} cửa sổ sẽ nhỏ hơn 100×100; hãy đổi số cột hoặc kích thước",
            wanted.width, wanted.height)
    })?;
    Ok(size)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grid_size_keeps_the_set_size_and_only_shrinks_proportionally() {
        let work = Rect { x: 0, y: 0, width: 1920, height: 1040 };
        let set = Size { width: 600, height: 400 };
        // Fits: exactly the size the user set, never enlarged to fill the screen.
        assert_eq!(grid_size(1, 3, work, set, true).unwrap(), set);
        assert_eq!(grid_size(6, 3, work, set, true).unwrap(), set);
        // 4 columns of 600 px do not fit 1920: shrink to 480 wide, keep 3:2.
        let shrunk = grid_size(8, 4, work, set, true).unwrap();
        assert_eq!(shrunk, Size { width: 480, height: 320 });
        assert!(arrange(8, shrunk, work, 4, Layout::Grid).is_ok());
        // Height-limited: 9 rows of 400 px into 1040.
        let tall = grid_size(9, 1, work, set, true).unwrap();
        assert_eq!(tall, Size { width: 172, height: 115 });
        assert!(arrange(9, tall, work, 1, Layout::Grid).is_ok());
        // Shrinking off: unchanged, and arrange reports the overflow.
        assert_eq!(grid_size(8, 4, work, set, false).unwrap(), set);
        assert!(arrange(8, set, work, 4, Layout::Grid).is_err());
        // Would go below 100×100.
        assert!(grid_size(30, 1, work, set, true).is_err());
    }

    #[test]
    fn fit_grid_fills_the_work_area_and_uses_only_needed_columns() {
        let work = Rect { x: -1920, y: 0, width: 1920, height: 1040 };
        assert_eq!(fit_grid_size(6, 3, work).unwrap(), Size { width: 640, height: 520 });
        assert_eq!(fit_grid_size(2, 3, work).unwrap(), Size { width: 960, height: 1040 });
        assert_eq!(fit_grid_size(5, 2, work).unwrap(), Size { width: 960, height: 346 });
        let size = fit_grid_size(7, 3, work).unwrap();
        let rects = arrange(7, size, work, 3, Layout::Grid).unwrap();
        assert_eq!(rects.len(), 7);
        for r in &rects {
            assert!(r.x >= work.x && r.x + r.width <= work.x + work.width);
            assert!(r.y >= work.y && r.y + r.height <= work.y + work.height);
        }
    }

    #[test]
    fn fit_grid_rejects_cells_below_minimum_and_bad_input() {
        let work = Rect { x: 0, y: 0, width: 1920, height: 1040 };
        assert_eq!(fit_grid_size(40, 4, work).unwrap().height, 104); // 10 rows still fit
        assert!(fit_grid_size(44, 4, work).is_err()); // 11 rows of 94 px do not
        assert!(fit_grid_size(11, 1, work).is_err());
        assert!(fit_grid_size(4, 0, work).is_err());
        assert!(fit_grid_size(0, 2, work).is_err());
    }

    fn area() -> Rect {
        Rect { x: -1920, y: -100, width: 1920, height: 1080 }
    }

    #[test]
    fn grid_preserves_negative_monitor_origin_and_outer_dimensions() {
        let rects = arrange(4, Size::default(), area(), 2, Layout::Grid).unwrap();
        assert_eq!(rects[0], Rect { x: -1920, y: -100, width: 500, height: 300 });
        assert_eq!(rects[1].x, -1420);
        assert_eq!(rects[2].y, 200);
        for rect in rects {
            assert!(rect.x >= area().x);
            assert!(rect.y >= area().y);
            assert!(rect.x + rect.width <= area().x + area().width);
            assert!(rect.y + rect.height <= area().y + area().height);
        }
    }

    #[test]
    fn grid_rejects_offscreen_layout_and_zero_columns() {
        assert!(arrange(8, Size::default(), area(), 4, Layout::Grid).is_err());
        assert!(arrange(1, Size::default(), area(), 0, Layout::Grid).is_err());
        assert!(arrange(1, Size { width: 500, height: 1081 }, area(), 1, Layout::Grid).is_err());
    }

    #[test]
    fn unused_grid_columns_do_not_consume_space() {
        assert!(arrange(1, Size::default(), area(), usize::MAX, Layout::Grid).is_ok());
    }

    #[test]
    fn cascade_wraps_without_losing_reachability() {
        let small = Rect { x: 10, y: 20, width: 560, height: 360 };
        let rects = arrange(4, Size::default(), small, 0, Layout::Cascade).unwrap();
        assert_eq!(rects[0].x, 10);
        assert_eq!(rects[1].x, 40);
        assert_eq!(rects[2].x, 70);
        assert_eq!(rects[3], rects[0]);
        assert_eq!(rects[2].y + rects[2].height, small.y + small.height);
    }

    #[test]
    fn malformed_geometry_does_not_overflow_or_allocate_unbounded_memory() {
        let bad = Rect { x: i32::MAX, y: 0, width: 1000, height: 1000 };
        assert!(arrange(1, Size::default(), bad, 1, Layout::Grid).is_err());
        assert!(arrange(usize::MAX, Size::default(), area(), 1, Layout::Cascade).is_err());
        assert!(arrange(0, Size::default(), area(), 1, Layout::Grid).unwrap().is_empty());
    }
}
