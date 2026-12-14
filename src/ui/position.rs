//! Cross-session overlay window position persistence.
//!
//! Under Wayland's `xdg-shell`, unmapping a window destroys its server-side placement
//! so re-opening snaps it back to the WM's default corner. Preferring GDK's X11 backend
//! (with automatic fallback to Wayland when X11/Xwayland is unavailable) lets us save
//! the exact `(x, y)` root coordinates before hiding and restore them on map/present.

use std::ffi::{c_int, c_ulong, c_void};
use std::sync::OnceLock;

use gtk4 as gtk;
use gtk::glib::translate::ToGlibPtr;
use gtk::prelude::*;
use libadwaita as adw;

/// Prefer X11/Xwayland when the user hasn't explicitly forced `GDK_BACKEND`,
/// falling back cleanly to Wayland if X11 isn't running.
pub fn prefer_x11_backend() {
    if std::env::var_os("GDK_BACKEND").is_none() {
        gtk::gdk::set_allowed_backends("x11,wayland");
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScreenRect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

#[derive(Clone, Copy)]
struct X11Fns {
    gdk_x11_display_get_xdisplay: unsafe extern "C" fn(*mut c_void) -> *mut c_void,
    gdk_x11_surface_get_xid: unsafe extern "C" fn(*mut c_void) -> c_ulong,
    x_default_root_window: unsafe extern "C" fn(*mut c_void) -> c_ulong,
    x_move_window: unsafe extern "C" fn(*mut c_void, c_ulong, c_int, c_int) -> c_int,
    x_translate_coordinates: unsafe extern "C" fn(
        *mut c_void,
        c_ulong,
        c_ulong,
        c_int,
        c_int,
        *mut c_int,
        *mut c_int,
        *mut c_ulong,
    ) -> c_int,
    x_flush: unsafe extern "C" fn(*mut c_void) -> c_int,
}

unsafe fn load_sym(handle: *mut c_void, name: &[u8]) -> Option<*mut c_void> {
    let ptr = libc::dlsym(handle, name.as_ptr().cast());
    if ptr.is_null() { None } else { Some(ptr) }
}

fn x11_fns() -> Option<&'static X11Fns> {
    static FNS: OnceLock<Option<X11Fns>> = OnceLock::new();
    FNS.get_or_init(|| unsafe {
        let self_handle = libc::dlopen(std::ptr::null(), libc::RTLD_LAZY);
        let gtk_handle = if !self_handle.is_null() {
            self_handle
        } else {
            libc::dlopen(b"libgtk-4.so.1\0".as_ptr().cast(), libc::RTLD_LAZY | libc::RTLD_NOLOAD)
        };
        if gtk_handle.is_null() {
            return None;
        }
        let x11_handle = libc::dlopen(b"libX11.so.6\0".as_ptr().cast(), libc::RTLD_LAZY | libc::RTLD_LOCAL);
        if x11_handle.is_null() {
            return None;
        }

        let gdk_xdisplay = load_sym(gtk_handle, b"gdk_x11_display_get_xdisplay\0")
            .or_else(|| {
                let h = libc::dlopen(b"libgtk-4.so.1\0".as_ptr().cast(), libc::RTLD_LAZY | libc::RTLD_NOLOAD);
                if h.is_null() { None } else { load_sym(h, b"gdk_x11_display_get_xdisplay\0") }
            })?;
        let gdk_xid = load_sym(gtk_handle, b"gdk_x11_surface_get_xid\0")
            .or_else(|| {
                let h = libc::dlopen(b"libgtk-4.so.1\0".as_ptr().cast(), libc::RTLD_LAZY | libc::RTLD_NOLOAD);
                if h.is_null() { None } else { load_sym(h, b"gdk_x11_surface_get_xid\0") }
            })?;

        let x_default_root_window = load_sym(x11_handle, b"XDefaultRootWindow\0")?;
        let x_move_window = load_sym(x11_handle, b"XMoveWindow\0")?;
        let x_translate_coordinates = load_sym(x11_handle, b"XTranslateCoordinates\0")?;
        let x_flush = load_sym(x11_handle, b"XFlush\0")?;

        Some(X11Fns {
            gdk_x11_display_get_xdisplay: std::mem::transmute(gdk_xdisplay),
            gdk_x11_surface_get_xid: std::mem::transmute(gdk_xid),
            x_default_root_window: std::mem::transmute(x_default_root_window),
            x_move_window: std::mem::transmute(x_move_window),
            x_translate_coordinates: std::mem::transmute(x_translate_coordinates),
            x_flush: std::mem::transmute(x_flush),
        })
    })
    .as_ref()
}

fn x11_handles(window: &adw::Window) -> Option<(&'static X11Fns, *mut c_void, c_ulong)> {
    let fns = x11_fns()?;
    let surface = window.surface()?;
    let display = surface.display();
    if !display.type_().name().starts_with("GdkX11")
        || !surface.type_().name().starts_with("GdkX11")
    {
        return None;
    }
    let display_ptr: *mut gtk::gdk::ffi::GdkDisplay = display.to_glib_none().0;
    let surface_ptr: *mut gtk::gdk::ffi::GdkSurface = surface.to_glib_none().0;
    let xdisplay = unsafe { (fns.gdk_x11_display_get_xdisplay)(display_ptr.cast()) };
    let xid = unsafe { (fns.gdk_x11_surface_get_xid)(surface_ptr.cast()) };
    if xdisplay.is_null() || xid == 0 {
        return None;
    }
    Some((fns, xdisplay, xid))
}

/// Read the window's current global `(x, y)` coordinates in X11 root pixels.
pub fn read_window_pos(window: &adw::Window) -> Option<(i32, i32)> {
    if !window.is_visible() {
        return None;
    }
    let (fns, xdisplay, xid) = x11_handles(window)?;
    unsafe {
        let root = (fns.x_default_root_window)(xdisplay);
        let mut rx: c_int = 0;
        let mut ry: c_int = 0;
        let mut child: c_ulong = 0;
        let ok = (fns.x_translate_coordinates)(
            xdisplay,
            xid,
            root,
            0,
            0,
            &mut rx,
            &mut ry,
            &mut child,
        );
        if ok != 0 {
            Some((rx, ry))
        } else {
            None
        }
    }
}

/// Move the window's X11 surface to global `(x, y)` coordinates.
pub fn move_window(window: &adw::Window, x: i32, y: i32) {
    let Some((fns, xdisplay, xid)) = x11_handles(window) else {
        return;
    };
    unsafe {
        (fns.x_move_window)(xdisplay, xid, x, y);
        (fns.x_flush)(xdisplay);
    }
}

/// Collect current monitor rectangles in X11 device pixels.
fn monitor_rects() -> Vec<ScreenRect> {
    let Some(display) = gtk::gdk::Display::default() else {
        return Vec::new();
    };
    let list = display.monitors();
    let mut rects = Vec::with_capacity(list.n_items() as usize);
    for i in 0..list.n_items() {
        if let Some(mon) = list
            .item(i)
            .and_then(|o| o.downcast::<gtk::gdk::Monitor>().ok())
        {
            let s = mon.scale_factor().max(1);
            let g = mon.geometry();
            rects.push(ScreenRect {
                x: g.x() * s,
                y: g.y() * s,
                width: g.width() * s,
                height: g.height() * s,
            });
        }
    }
    rects
}

/// Sensible first-run placement: top-right below the panel bar near the tray area.
pub fn default_position_for_rect(mon: ScreenRect, win_w: i32, scale: i32) -> (i32, i32) {
    let margin_x = 16 * scale.max(1);
    let top_offset = 42 * scale.max(1);
    let x = mon.x + (mon.width - win_w - margin_x).max(0);
    let y = mon.y + top_offset;
    (x, y)
}

/// Clamp a saved `(x, y)` onto the nearest active monitor so the top drag area
/// never ends up unreachable offscreen after monitor hotplug/unplug.
pub fn clamp_position_to_rects(
    pos: (i32, i32),
    win_w: i32,
    scale: i32,
    monitors: &[ScreenRect],
) -> (i32, i32) {
    let Some(nearest) = monitors.iter().min_by_key(|m| {
        let cx = (pos.0 + win_w / 2).clamp(m.x, m.x + m.width);
        let cy = (pos.1 + 20 * scale.max(1)).clamp(m.y, m.y + m.height);
        let dx = i64::from(pos.0 + win_w / 2 - cx);
        let dy = i64::from(pos.1 + 20 * scale.max(1) - cy);
        dx * dx + dy * dy
    }) else {
        return pos;
    };

    let min_x = nearest.x;
    let max_x = (nearest.x + nearest.width - win_w).max(nearest.x);
    let min_y = nearest.y;
    let max_y = (nearest.y + nearest.height - 120 * scale.max(1)).max(nearest.y);

    (pos.0.clamp(min_x, max_x), pos.1.clamp(min_y, max_y))
}

/// Resolve the target `(x, y)` for showing the window (restoring `saved`, or defaulting
/// to top-right on first ever launch), clamped to current monitors.
pub fn target_position(window: &adw::Window, saved: Option<(i32, i32)>) -> (i32, i32) {
    let scale = window.scale_factor().max(1);
    let win_w = window.width().max(368) * scale;
    let monitors = monitor_rects();
    match saved {
        Some(pos) => clamp_position_to_rects(pos, win_w, scale, &monitors),
        None => match monitors.first().copied() {
            Some(mon) => default_position_for_rect(mon, win_w, scale),
            None => (120, 48),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_position_places_top_right_below_bar() {
        let mon = ScreenRect {
            x: 0,
            y: 0,
            width: 1920,
            height: 1200,
        };
        assert_eq!(default_position_for_rect(mon, 368, 1), (1536, 42));
    }

    #[test]
    fn clamp_preserves_valid_position_across_monitors() {
        let monitors = [
            ScreenRect {
                x: 0,
                y: 0,
                width: 1920,
                height: 1200,
            },
            ScreenRect {
                x: 1920,
                y: 0,
                width: 2560,
                height: 1440,
            },
        ];
        assert_eq!(clamp_position_to_rects((900, 300), 368, 1, &monitors), (900, 300));
        assert_eq!(clamp_position_to_rects((2400, 200), 368, 1, &monitors), (2400, 200));
    }

    #[test]
    fn clamp_recovers_offscreen_position_to_nearest_monitor() {
        let monitors = [ScreenRect {
            x: 0,
            y: 0,
            width: 1920,
            height: 1200,
        }];
        assert_eq!(
            clamp_position_to_rects((2800, 1500), 368, 1, &monitors),
            (1552, 1080)
        );
        assert_eq!(clamp_position_to_rects((-200, -40), 368, 1, &monitors), (0, 0));
    }
}
