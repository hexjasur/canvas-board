//! Opens the window in the middle of the screen, at the size it had last time.

/// Outer frame (x, y, width, height) in the middle of `work`, the part of the screen that
/// the taskbar leaves free. Everything is in pixels; `want` is the wish for the size.
#[cfg_attr(not(windows), allow(dead_code))]
fn place(work: [i32; 4], want: [i32; 2]) -> [i32; 4] {
    // a window that would touch the edges looks like a mistake, so leave some room
    let side = |want: i32, room: i32| want.min(room - room / 16);
    let (w, h) = (side(want[0], work[2]), side(want[1], work[3]));
    [work[0] + (work[2] - w) / 2, work[1] + (work[3] - h) / 2, w, h]
}

/// `size` is the inner size in points, before the scaling set in Windows.
#[cfg(windows)]
pub fn center(cc: &eframe::CreationContext<'_>, size: [f32; 2]) {
    use eframe::wgpu::rwh::{HasWindowHandle, RawWindowHandle};
    use windows::Win32::Foundation::{HWND, RECT};
    use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow};
    use windows::Win32::UI::HiDpi::GetDpiForWindow;
    use windows::Win32::UI::WindowsAndMessaging::{GetClientRect, GetWindowRect, SWP_NOACTIVATE, SWP_NOZORDER, SetWindowPos};

    let Ok(RawWindowHandle::Win32(h)) = cc.window_handle().map(|h| h.as_raw()) else { return };
    let hwnd = HWND(h.hwnd.get() as *mut _);
    let (mut outer, mut inner) = (RECT::default(), RECT::default());
    let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    // SAFETY: the handle is of our own window, which is alive while the app is being made
    unsafe {
        if GetWindowRect(hwnd, &mut outer).is_err()
            || GetClientRect(hwnd, &mut inner).is_err()
            || !GetMonitorInfoW(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST), &mut info).as_bool()
        {
            return;
        }
        let scale = GetDpiForWindow(hwnd) as f32 / 96.0;
        let frame = [outer.right - outer.left - inner.right, outer.bottom - outer.top - inner.bottom];
        let want = [0, 1].map(|k| (size[k] * scale).round() as i32 + frame[k]);
        let r = info.rcWork;
        let [x, y, w, h] = place([r.left, r.top, r.right - r.left, r.bottom - r.top], want);
        let _ = SetWindowPos(hwnd, None, x, y, w, h, SWP_NOZORDER | SWP_NOACTIVATE);
    }
}

#[cfg(test)]
mod tests {
    use super::place;

    #[test]
    fn window_is_centered_and_clear_of_the_taskbar() {
        // 1920x1080 at 125 % with a 60 px taskbar: 1440x900 points would be 1125 px high
        let work = [0, 0, 1920, 1020];
        let [x, y, w, h] = place(work, [1802, 1165]);
        assert!(x > 0 && y > 0 && x + w < 1920 && y + h < 1020, "{x} {y} {w} {h}");
        assert!((2 * x + w - 1920).abs() <= 1 && (2 * y + h - 1020).abs() <= 1);
        // enough room: the size asked for, also on a second screen left of the first
        assert_eq!(place([-2560, 0, 2560, 1400], [1442, 932]), [-2001, 234, 1442, 932]);
    }
}
