//! Moving and resizing the window you were in: halves, corners, thirds, the next screen. Windows
//! and X11, like switching windows (switcher.rs).

use std::cell::RefCell;
use std::collections::HashMap;

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

/// A window as it is now, by the edges you see, and the screens it could go on (without their
/// taskbars), left to right.
pub struct Now {
    frame: Rect,
    maximized: bool,
    resizable: bool,
    screens: Vec<Rect>,
    /// Which of `screens` it's on.
    on: usize,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Place {
    LeftHalf,
    RightHalf,
    TopHalf,
    BottomHalf,
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
    FirstThird,
    MiddleThird,
    LastThird,
    FirstTwoThirds,
    LastTwoThirds,
    Maximize,
    AlmostMaximize,
    Center,
    Restore,
    NextScreen,
    PreviousScreen,
}

impl Place {
    pub const ALL: [Place; 19] = [
        Place::LeftHalf,
        Place::RightHalf,
        Place::TopHalf,
        Place::BottomHalf,
        Place::Maximize,
        Place::AlmostMaximize,
        Place::Center,
        Place::Restore,
        Place::TopLeft,
        Place::TopRight,
        Place::BottomLeft,
        Place::BottomRight,
        Place::FirstThird,
        Place::MiddleThird,
        Place::LastThird,
        Place::FirstTwoThirds,
        Place::LastTwoThirds,
        Place::NextScreen,
        Place::PreviousScreen,
    ];

    /// (id, title, words it's found by). Its icon has the id's name.
    pub fn describe(self) -> (&'static str, &'static str, &'static str) {
        match self {
            Place::LeftHalf => ("left-half", "Left Half", "snap tile split side"),
            Place::RightHalf => ("right-half", "Right Half", "snap tile split side"),
            Place::TopHalf => ("top-half", "Top Half", "snap tile split upper"),
            Place::BottomHalf => ("bottom-half", "Bottom Half", "snap tile split lower"),
            Place::TopLeft => ("top-left", "Top Left Quarter", "snap tile corner"),
            Place::TopRight => ("top-right", "Top Right Quarter", "snap tile corner"),
            Place::BottomLeft => ("bottom-left", "Bottom Left Quarter", "snap tile corner"),
            Place::BottomRight => ("bottom-right", "Bottom Right Quarter", "snap tile corner"),
            Place::FirstThird => ("first-third", "First Third", "snap tile left column"),
            Place::MiddleThird => ("middle-third", "Middle Third", "snap tile centre center column"),
            Place::LastThird => ("last-third", "Last Third", "snap tile right column"),
            Place::FirstTwoThirds => ("first-two-thirds", "First Two Thirds", "snap tile left wide"),
            Place::LastTwoThirds => ("last-two-thirds", "Last Two Thirds", "snap tile right wide"),
            Place::Maximize => ("maximize", "Maximize", "maximise full screen fill big"),
            Place::AlmostMaximize => ("almost-maximize", "Almost Maximize", "maximise big large gap"),
            Place::Center => ("center", "Center", "centre middle"),
            Place::Restore => ("restore", "Restore", "undo previous size back original"),
            Place::NextScreen => ("next-screen", "Next Screen", "display monitor move other"),
            Place::PreviousScreen => ("previous-screen", "Previous Screen", "display monitor move other"),
        }
    }

    /// The part of the screen it fills, as left, top, right and bottom from 0 to 1.
    fn part(self) -> Option<[f64; 4]> {
        const THIRD: f64 = 1.0 / 3.0;
        Some(match self {
            Place::LeftHalf => [0.0, 0.0, 0.5, 1.0],
            Place::RightHalf => [0.5, 0.0, 1.0, 1.0],
            Place::TopHalf => [0.0, 0.0, 1.0, 0.5],
            Place::BottomHalf => [0.0, 0.5, 1.0, 1.0],
            Place::TopLeft => [0.0, 0.0, 0.5, 0.5],
            Place::TopRight => [0.5, 0.0, 1.0, 0.5],
            Place::BottomLeft => [0.0, 0.5, 0.5, 1.0],
            Place::BottomRight => [0.5, 0.5, 1.0, 1.0],
            Place::FirstThird => [0.0, 0.0, THIRD, 1.0],
            Place::MiddleThird => [THIRD, 0.0, 2.0 * THIRD, 1.0],
            Place::LastThird => [2.0 * THIRD, 0.0, 1.0, 1.0],
            Place::FirstTwoThirds => [0.0, 0.0, 2.0 * THIRD, 1.0],
            Place::LastTwoThirds => [THIRD, 0.0, 1.0, 1.0],
            Place::AlmostMaximize => [0.05, 0.05, 0.95, 0.95],
            Place::Maximize | Place::Center | Place::Restore | Place::NextScreen | Place::PreviousScreen => return None,
        })
    }
}

impl Rect {
    fn part(self, [left, top, right, bottom]: [f64; 4]) -> Rect {
        // Edges are rounded, not sizes, so two halves always meet.
        let across = |f: f64| self.x + (f64::from(self.width) * f).round() as i32;
        let down = |f: f64| self.y + (f64::from(self.height) * f).round() as i32;
        Rect { x: across(left), y: down(top), width: across(right) - across(left), height: down(bottom) - down(top) }
    }

    /// The same to within a few pixels: some apps only take sizes in steps (terminals, say).
    fn near(self, other: Rect) -> bool {
        const SLACK: i32 = 16;
        (self.x - other.x).abs() <= SLACK
            && (self.y - other.y).abs() <= SLACK
            && (self.width - other.width).abs() <= SLACK
            && (self.height - other.height).abs() <= SLACK
    }

    fn centred(self, width: i32, height: i32) -> Rect {
        let (width, height) = (width.min(self.width), height.min(self.height));
        Rect { x: self.x + (self.width - width) / 2, y: self.y + (self.height - height) / 2, width, height }
    }
}

/// Where a window goes. A half pressed again becomes two thirds, then one third, then a half.
fn target(place: Place, now: &Now) -> Option<Rect> {
    let screen = *now.screens.get(now.on)?;
    if let Some(part) = place.part() {
        let steps: Vec<Rect> = [0.5, 2.0 / 3.0, 1.0 / 3.0]
            .iter()
            .filter_map(|&f| match place {
                Place::LeftHalf => Some([0.0, 0.0, f, 1.0]),
                Place::RightHalf => Some([1.0 - f, 0.0, 1.0, 1.0]),
                Place::TopHalf => Some([0.0, 0.0, 1.0, f]),
                Place::BottomHalf => Some([0.0, 1.0 - f, 1.0, 1.0]),
                _ => None,
            })
            .map(|p| screen.part(p))
            .collect();
        let at = steps.iter().position(|s| !now.maximized && s.near(now.frame));
        return Some(at.map_or_else(|| screen.part(part), |i| steps[(i + 1) % steps.len()]));
    }
    let n = now.screens.len();
    let other = match place {
        Place::Center => return Some(screen.centred(now.frame.width, now.frame.height)),
        Place::NextScreen if n > 1 => now.screens[(now.on + 1) % n],
        Place::PreviousScreen if n > 1 => now.screens[(now.on + n - 1) % n],
        _ => return None,
    };
    // The same part of the other screen as it had of this one.
    let across = |v: i32| (f64::from(v - screen.x) / f64::from(screen.width)).clamp(0.0, 1.0);
    let down = |v: i32| (f64::from(v - screen.y) / f64::from(screen.height)).clamp(0.0, 1.0);
    let f = now.frame;
    if now.resizable {
        return Some(other.part([across(f.x), down(f.y), across(f.x + f.width), down(f.y + f.height)]));
    }
    Some(other.centred(f.width, f.height))
}

thread_local! {
    /// For each window arranged: how it was before (none for maximized), and where it was put, for
    /// Restore.
    static BEFORE: RefCell<HashMap<u64, (Option<Rect>, Rect)>> = RefCell::default();
}

/// Moves window `id`. Says why if it can't.
pub fn arrange(id: u64, place: Place) -> Result<(), String> {
    let now = imp::read(id)?;
    if place == Place::Restore {
        return match BEFORE.with_borrow_mut(|b| b.remove(&id)) {
            Some((Some(before), _)) => imp::put(id, before, now.resizable),
            Some((None, _)) => imp::maximize(id),
            None if now.maximized => imp::restore(id),
            None => Err("it hasn't been moved from here".into()),
        };
    }
    if place == Place::Maximize {
        return imp::maximize(id);
    }
    let Some(to) = target(place, &now) else { return Err("there's only one screen".into()) };
    imp::put(id, to, now.resizable)?;
    BEFORE.with_borrow_mut(|b| {
        // Moved from here already and left there: Restore goes back to how it was before all that.
        let first = b.get(&id).filter(|(_, put)| put.near(now.frame)).map_or((!now.maximized).then_some(now.frame), |(before, _)| *before);
        b.insert(id, (first, to));
    });
    if now.maximized && matches!(place, Place::NextScreen | Place::PreviousScreen) {
        imp::maximize(id)?;
    }
    Ok(())
}

#[cfg(windows)]
mod imp {
    use super::{Now, Rect};
    use crate::switcher::handle;
    use windows::Win32::Foundation::{HWND, LPARAM, POINT, RECT};
    use windows::Win32::Graphics::Dwm::{DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute};
    use windows::Win32::Graphics::Gdi::{
        EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint, MonitorFromWindow,
    };
    use windows::Win32::UI::HiDpi::{GetWindowDpiAwarenessContext, SetThreadDpiAwarenessContext};
    use windows::Win32::UI::WindowsAndMessaging::{
        GWL_STYLE, GetWindowLongPtrW, GetWindowRect, IsHungAppWindow, IsIconic, IsWindow, IsZoomed, SET_WINDOW_POS_FLAGS, SW_MAXIMIZE,
        SW_RESTORE, SWP_NOACTIVATE, SWP_NOOWNERZORDER, SWP_NOSIZE, SWP_NOZORDER, SetWindowPos, ShowWindow, WS_THICKFRAME,
    };
    use windows::core::BOOL;

    fn rect(r: RECT) -> Rect {
        Rect { x: r.left, y: r.top, width: r.right - r.left, height: r.bottom - r.top }
    }

    /// The window with the invisible edges Windows adds for resizing, and without them.
    unsafe fn frames(window: HWND) -> Result<(Rect, Rect), String> {
        let (mut outer, mut seen) = (RECT::default(), RECT::default());
        unsafe {
            GetWindowRect(window, &mut outer).map_err(|e| e.to_string())?;
            let size = size_of::<RECT>() as u32;
            if DwmGetWindowAttribute(window, DWMWA_EXTENDED_FRAME_BOUNDS, &mut seen as *mut RECT as *mut _, size).is_err() {
                seen = outer;
            }
        }
        Ok((rect(outer), rect(seen)))
    }

    pub fn read(id: u64) -> Result<Now, String> {
        let window = handle(id);
        unsafe extern "system" fn each(monitor: HMONITOR, _: HDC, _: *mut RECT, found: LPARAM) -> BOOL {
            unsafe { (*(found.0 as *mut Vec<HMONITOR>)).push(monitor) };
            BOOL(1)
        }
        unsafe {
            if !IsWindow(Some(window)).as_bool() {
                return Err("that window has closed".into());
            }
            // Moving it would wait for it to answer.
            if IsHungAppWindow(window).as_bool() {
                return Err("that app isn't responding".into());
            }
            let mut monitors: Vec<HMONITOR> = Vec::new();
            let _ = EnumDisplayMonitors(None, None, Some(each), LPARAM(&mut monitors as *mut Vec<HMONITOR> as isize));
            let mut screens: Vec<(HMONITOR, Rect)> = monitors
                .into_iter()
                .filter_map(|m| {
                    let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
                    GetMonitorInfoW(m, &mut info).as_bool().then(|| (m, rect(info.rcWork)))
                })
                .collect();
            screens.sort_by_key(|(_, r)| (r.x, r.y));
            let on = MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST);
            Ok(Now {
                frame: frames(window)?.1,
                maximized: IsZoomed(window).as_bool(),
                resizable: GetWindowLongPtrW(window, GWL_STYLE) as u32 & WS_THICKFRAME.0 != 0,
                on: screens.iter().position(|(m, _)| *m == on).unwrap_or(0),
                screens: screens.into_iter().map(|(_, r)| r).collect(),
            })
        }
    }

    /// SetWindowPos, in the window's own coordinates. An app Windows scales itself has others than
    /// ours, and with a border over the edge onto a screen of another scale, ours come out as the
    /// wrong size.
    unsafe fn place(window: HWND, to: Rect, flags: SET_WINDOW_POS_FLAGS) -> windows::core::Result<()> {
        let area = |monitor| {
            let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
            let _ = unsafe { GetMonitorInfoW(monitor, &mut info) };
            rect(info.rcMonitor)
        };
        unsafe {
            let middle = POINT { x: to.x + to.width / 2, y: to.y + to.height / 2 };
            let monitor = MonitorFromPoint(middle, MONITOR_DEFAULTTONEAREST);
            let ours = area(monitor);
            let before = SetThreadDpiAwarenessContext(GetWindowDpiAwarenessContext(window));
            let its = area(monitor);
            let scale = f64::from(its.width) / f64::from(ours.width.max(1));
            let by = |v: i32| (f64::from(v) * scale).round() as i32;
            let (x, y) = (its.x + by(to.x - ours.x), its.y + by(to.y - ours.y));
            let done = SetWindowPos(window, None, x, y, by(to.width), by(to.height), flags);
            SetThreadDpiAwarenessContext(before);
            done
        }
    }

    pub fn put(id: u64, to: Rect, resize: bool) -> Result<(), String> {
        let window = handle(id);
        unsafe {
            if IsZoomed(window).as_bool() || IsIconic(window).as_bool() {
                let _ = ShowWindow(window, SW_RESTORE);
            }
            let flags = SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOOWNERZORDER | if resize { Default::default() } else { SWP_NOSIZE };
            // Twice when needed: arriving on a screen with another scale resizes it, and changes how
            // wide its invisible edges are.
            for _ in 0..2 {
                let (outer, seen) = frames(window)?;
                let (left, top) = (seen.x - outer.x, seen.y - outer.y);
                let (width, height) = (to.width + outer.width - seen.width, to.height + outer.height - seen.height);
                place(window, Rect { x: to.x - left, y: to.y - top, width, height }, flags)
                    .map_err(|_| "Windows doesn't let Tendril move that one (it may run as administrator)".to_string())?;
                if frames(window)?.1 == to {
                    break;
                }
            }
        }
        Ok(())
    }

    pub fn maximize(id: u64) -> Result<(), String> {
        unsafe {
            let _ = ShowWindow(handle(id), SW_MAXIMIZE);
            if IsZoomed(handle(id)).as_bool() { Ok(()) } else { Err("that window can't be maximized".into()) }
        }
    }

    pub fn restore(id: u64) -> Result<(), String> {
        let _ = unsafe { ShowWindow(handle(id), SW_RESTORE) };
        Ok(())
    }
}

#[cfg(target_os = "linux")]
mod imp {
    use super::{Now, Rect};
    use crate::switcher::{Error, atom, message, words};
    use x11rb::connection::Connection;
    use x11rb::protocol::randr::ConnectionExt as _;
    use x11rb::protocol::xproto::{AtomEnum, ConnectionExt as _};
    use x11rb::rust_connection::RustConnection;

    struct Frame {
        seen: Rect,
        /// What the window manager's borders (more than none) or the app's own shadow (less) add
        /// to the window itself: left, right, top, bottom.
        edges: [i32; 4],
    }

    fn frame(conn: &RustConnection, root: u32, window: u32) -> Result<Frame, Error> {
        let size = conn.get_geometry(window)?.reply()?;
        let at = conn.translate_coordinates(window, root, 0, 0)?.reply()?;
        let four = |name: &str, sign: i32| -> Result<Option<[i32; 4]>, Error> {
            let e = words(conn, window, atom(conn, name)?, AtomEnum::CARDINAL)?;
            Ok(<[u32; 4]>::try_from(e).ok().map(|e| e.map(|v| v as i32 * sign)))
        };
        let edges = match four("_GTK_FRAME_EXTENTS", -1)? {
            Some(shadow) => shadow,
            None => four("_NET_FRAME_EXTENTS", 1)?.unwrap_or_default(),
        };
        let [left, right, top, bottom] = edges;
        let seen = Rect {
            x: i32::from(at.dst_x) - left,
            y: i32::from(at.dst_y) - top,
            width: i32::from(size.width) + left + right,
            height: i32::from(size.height) + top + bottom,
        };
        Ok(Frame { seen, edges })
    }

    fn look(id: u64) -> Result<Now, Error> {
        let (conn, screen) = x11rb::connect(None)?;
        let root = conn.setup().roots[screen].root;
        let window = u32::try_from(id)?;
        let seen = frame(&conn, root, window)?.seen;
        let state = words(&conn, window, atom(&conn, "_NET_WM_STATE")?, AtomEnum::ATOM)?;
        // One rectangle for the whole desktop, less its panels; each screen is what they share.
        let work = words(&conn, root, atom(&conn, "_NET_WORKAREA")?, AtomEnum::CARDINAL)?;
        let monitors = conn.randr_get_monitors(root, true)?.reply()?.monitors;
        let mut screens: Vec<Rect> = monitors
            .iter()
            .map(|m| {
                let (x, y) = (i32::from(m.x), i32::from(m.y));
                let (right, bottom) = (x + i32::from(m.width), y + i32::from(m.height));
                match work.first_chunk::<4>().map(|w| w.map(|v| v as i32)) {
                    Some([wx, wy, ww, wh]) if ww > 0 && wh > 0 => {
                        let (l, t) = (x.max(wx), y.max(wy));
                        Rect { x: l, y: t, width: right.min(wx + ww) - l, height: bottom.min(wy + wh) - t }
                    }
                    _ => Rect { x, y, width: right - x, height: bottom - y },
                }
            })
            .filter(|r| r.width > 0 && r.height > 0)
            .collect();
        screens.sort_by_key(|r| (r.x, r.y));
        let (cx, cy) = (seen.x + seen.width / 2, seen.y + seen.height / 2);
        let on = screens.iter().position(|s| cx >= s.x && cx < s.x + s.width && cy >= s.y && cy < s.y + s.height).unwrap_or(0);
        Ok(Now { frame: seen, maximized: state.contains(&atom(&conn, "_NET_WM_STATE_MAXIMIZED_VERT")?), resizable: true, screens, on })
    }

    pub fn read(id: u64) -> Result<Now, String> {
        look(id).map_err(|e| e.to_string())
    }

    fn maximized(id: u64, on: bool) -> Result<(), String> {
        let atoms = || -> Result<(u32, u32), Error> {
            let (conn, _) = x11rb::connect(None)?;
            Ok((atom(&conn, "_NET_WM_STATE_MAXIMIZED_VERT")?, atom(&conn, "_NET_WM_STATE_MAXIMIZED_HORZ")?))
        };
        let (vert, horz) = atoms().map_err(|e| e.to_string())?;
        message(id, "_NET_WM_STATE", [u32::from(on), vert, horz, 2, 0])
    }

    pub fn put(id: u64, to: Rect, _resize: bool) -> Result<(), String> {
        maximized(id, false)?;
        let edges = || -> Result<[i32; 4], Error> {
            let (conn, screen) = x11rb::connect(None)?;
            Ok(frame(&conn, conn.setup().roots[screen].root, u32::try_from(id)?)?.edges)
        };
        let [left, right, top, bottom] = edges().map_err(|e| e.to_string())?;
        // The place is the frame's corner (gravity 1); an app's own shadow hangs outside it.
        let (x, y) = (to.x + left.min(0), to.y + top.min(0));
        let (width, height) = ((to.width - left - right).max(1), (to.height - top - bottom).max(1));
        // Gravity, then which of the four are given, then that a tool like a pager asks.
        let flags = 1 | 0b1111 << 8 | 2 << 12;
        message(id, "_NET_MOVERESIZE_WINDOW", [flags, x as u32, y as u32, width as u32, height as u32])
    }

    pub fn maximize(id: u64) -> Result<(), String> {
        maximized(id, true)
    }

    pub fn restore(id: u64) -> Result<(), String> {
        maximized(id, false)
    }
}

#[cfg(target_os = "macos")]
mod imp {
    use super::{Now, Rect};

    pub fn read(_id: u64) -> Result<Now, String> {
        Err("moving windows isn't on macOS yet".into())
    }

    pub fn put(_id: u64, _to: Rect, _resize: bool) -> Result<(), String> {
        Err("moving windows isn't on macOS yet".into())
    }

    pub fn maximize(_id: u64) -> Result<(), String> {
        Err("moving windows isn't on macOS yet".into())
    }

    pub fn restore(_id: u64) -> Result<(), String> {
        Err("moving windows isn't on macOS yet".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LEFT: Rect = Rect { x: 0, y: 0, width: 1921, height: 1040 };
    const RIGHT: Rect = Rect { x: 1921, y: 100, width: 1000, height: 800 };

    fn window(x: i32, y: i32, width: i32, height: i32) -> Now {
        Now { frame: Rect { x, y, width, height }, maximized: false, resizable: true, screens: vec![LEFT, RIGHT], on: 0 }
    }

    #[test]
    fn halves_meet_and_step_through_sizes() {
        let mut now = window(100, 100, 800, 600);
        let left = target(Place::LeftHalf, &now).unwrap();
        let right = target(Place::RightHalf, &now).unwrap();
        assert_eq!(left.x + left.width, right.x);
        assert_eq!(right.x + right.width, LEFT.width);
        let mut widths = Vec::new();
        for _ in 0..4 {
            now.frame = target(Place::LeftHalf, &now).unwrap();
            widths.push(now.frame.width);
        }
        assert_eq!(widths, [961, 1281, 640, 961]);
    }

    #[test]
    fn keeps_its_part_on_the_next_screen() {
        let mut now = window(0, 0, 961, 1040);
        assert_eq!(target(Place::NextScreen, &now), Some(Rect { x: 1921, y: 100, width: 500, height: 800 }));
        assert_eq!(target(Place::PreviousScreen, &now), target(Place::NextScreen, &now), "two screens: both ways are the other one");
        now.resizable = false;
        now.frame = Rect { x: 0, y: 0, width: 400, height: 200 };
        assert_eq!(target(Place::NextScreen, &now), Some(Rect { x: 2221, y: 400, width: 400, height: 200 }));
        now.screens.truncate(1);
        assert_eq!(target(Place::NextScreen, &now), None);
    }

    #[test]
    fn centres_without_leaving_the_screen() {
        assert_eq!(target(Place::Center, &window(0, 0, 921, 40)), Some(Rect { x: 500, y: 500, width: 921, height: 40 }));
        assert_eq!(target(Place::Center, &window(0, 0, 5000, 5000)), Some(LEFT));
    }

    #[test]
    fn every_place_has_its_icon() {
        for p in Place::ALL {
            let (id, ..) = p.describe();
            assert!(p == Place::Restore || crate::icons::exists(id), "{id}");
        }
    }
}
