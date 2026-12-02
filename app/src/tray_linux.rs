//! Pro Internet Manager (Linux): system tray icon and single-instance guard.
//!
//! - Tray: a freedesktop StatusNotifierItem (KDE Plasma, also GNOME with the AppIndicator
//!   extension, XFCE, Cinnamon, ...) through the `ksni` crate, on its own thread.
//!   Left click: show the main window. Right click: menu with "Open Pro Internet Manager"
//!   and "Exit". When no tray host is running, closing the window exits the app (as on
//!   Windows when the tray icon could not be added).
//! - Single instance: an abstract Unix socket `\0pro-internet-manager[-port]`. The first copy
//!   listens on it; a second start connects, sends "show" and quits.
//! - Hide: on X11 (also XWayland) the window is really hidden; on native Wayland, where a
//!   client cannot hide its own window, it is minimized instead.

use std::io::{Read, Write};
use std::os::linux::net::SocketAddrExt;
use std::os::unix::net::{SocketAddr, UnixListener, UnixStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use ksni::blocking::TrayMethods as _;

static ICON_ADDED: AtomicBool = AtomicBool::new(false);
static HIDDEN: AtomicBool = AtomicBool::new(false);
static EXIT_REQUESTED: AtomicBool = AtomicBool::new(false);
static WAYLAND: AtomicBool = AtomicBool::new(false);
static CTX: OnceLock<egui::Context> = OnceLock::new();
static LISTENER: OnceLock<UnixListener> = OnceLock::new();
static HANDLE: Mutex<Option<ksni::blocking::Handle<PimTray>>> = Mutex::new(None);

fn socket_name() -> String {
    if crate::api_port() == crate::API_PORT {
        "pro-internet-manager".to_string()
    } else {
        format!("pro-internet-manager-{}", crate::api_port())
    }
}

/// Called by main once the window backend is known (true = native Wayland).
pub fn set_wayland(on: bool) {
    WAYLAND.store(on, Ordering::SeqCst);
}

/// Single instance: returns false when another (non-demo) instance already runs.
/// The running instance is asked to show its window.
pub fn acquire_single_instance() -> bool {
    let name = socket_name();
    let addr = match SocketAddr::from_abstract_name(name.as_bytes()) {
        Ok(a) => a,
        Err(e) => {
            crate::pimlog::warn(format!("Single-instance socket name invalid ({e}); continuing without it."));
            return true;
        }
    };
    match UnixListener::bind_addr(&addr) {
        Ok(listener) => {
            let _ = LISTENER.set(listener);
            std::thread::spawn(|| {
                let Some(listener) = LISTENER.get() else { return };
                for stream in listener.incoming().flatten() {
                    let mut stream = stream;
                    let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
                    let mut buf = [0u8; 16];
                    let n = stream.read(&mut buf).unwrap_or(0);
                    if &buf[..n] == b"show" {
                        crate::pimlog::info("Second start: showing the window of this instance.");
                        show_main();
                    }
                }
            });
            true
        }
        Err(_) => {
            // Name taken: another copy runs. Ask it to show its window (retry while it starts).
            for _ in 0..30 {
                if let Ok(mut stream) = UnixStream::connect_addr(&addr) {
                    let _ = stream.write_all(b"show");
                    crate::pimlog::info("Second start: asked the running instance to show its window; this instance exits.");
                    return false;
                }
                std::thread::sleep(Duration::from_millis(100));
            }
            crate::pimlog::warn("Another Pro Internet Manager instance holds the instance socket but does not answer; this instance exits.");
            false
        }
    }
}

pub fn is_running() -> bool {
    ICON_ADDED.load(Ordering::SeqCst)
}

pub fn is_hidden() -> bool {
    HIDDEN.load(Ordering::SeqCst)
}

pub fn take_exit_request() -> bool {
    EXIT_REQUESTED.swap(false, Ordering::SeqCst)
}

/// Hide the main window to the tray (called by the app on close / --minimized).
pub fn hide(ctx: &egui::Context) {
    HIDDEN.store(true, Ordering::SeqCst);
    if WAYLAND.load(Ordering::SeqCst) {
        ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
    } else {
        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
    }
}

/// Show and focus the main window (from the tray thread or the app).
pub fn show_main() {
    HIDDEN.store(false, Ordering::SeqCst);
    if let Some(ctx) = CTX.get() {
        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
        ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        ctx.request_repaint();
    }
}

struct PimTray {
    icon: ksni::Icon,
}

impl ksni::Tray for PimTray {
    fn id(&self) -> String {
        "pro-internet-manager".into()
    }
    fn title(&self) -> String {
        "Pro Internet Manager".into()
    }
    fn icon_name(&self) -> String {
        "pro-internet-manager".into()
    }
    fn icon_pixmap(&self) -> Vec<ksni::Icon> {
        vec![self.icon.clone()]
    }
    fn tool_tip(&self) -> ksni::ToolTip {
        ksni::ToolTip { title: "Pro Internet Manager".into(), ..Default::default() }
    }
    fn activate(&mut self, _x: i32, _y: i32) {
        show_main();
    }
    fn watcher_online(&self) {
        ICON_ADDED.store(true, Ordering::SeqCst);
    }
    fn watcher_offline(&self, _reason: ksni::OfflineReason) -> bool {
        // Tray host gone (e.g. plasmashell restarting): keep the service, it comes back online.
        crate::pimlog::warn("Tray host went offline; closing the window exits the app until it is back.");
        ICON_ADDED.store(false, Ordering::SeqCst);
        if is_hidden() {
            show_main();
        }
        true
    }
    fn menu(&self) -> Vec<ksni::MenuItem<Self>> {
        use ksni::menu::*;
        vec![
            StandardItem {
                label: "Open Pro Internet Manager".into(),
                activate: Box::new(|_| {
                    crate::pimlog::info("Tray menu: Open Pro Internet Manager");
                    show_main();
                }),
                ..Default::default()
            }
            .into(),
            MenuItem::Separator,
            StandardItem {
                label: "Exit".into(),
                icon_name: "application-exit".into(),
                activate: Box::new(|_| {
                    crate::pimlog::info("Tray menu: Exit requested");
                    EXIT_REQUESTED.store(true, Ordering::SeqCst);
                    if let Some(ctx) = CTX.get() {
                        ctx.request_repaint();
                    }
                }),
                ..Default::default()
            }
            .into(),
        ]
    }
}

/// RGBA (egui) -> ARGB32 network byte order (StatusNotifierItem).
fn argb_icon() -> ksni::Icon {
    let size = crate::theme::ICON_SIZE as i32;
    let mut data = Vec::with_capacity(crate::theme::ICON_RGBA.len());
    for px in crate::theme::ICON_RGBA.chunks_exact(4) {
        data.extend_from_slice(&[px[3], px[0], px[1], px[2]]);
    }
    ksni::Icon { width: size, height: size, data }
}

/// Start the tray. The second argument (Win32 window handle) is unused on Linux.
/// At login the app can start before the desktop's tray host (e.g. plasmashell), so a failed
/// registration is retried every 2 s for up to 2 minutes, in the background.
pub fn start(ctx: egui::Context, _main_window: isize) {
    let _ = CTX.set(ctx);
    if try_spawn(true) {
        return;
    }
    std::thread::spawn(|| {
        for _ in 0..60 {
            std::thread::sleep(Duration::from_secs(2));
            if try_spawn(false) {
                return;
            }
        }
        crate::pimlog::warn("Tray icon still unavailable after 2 minutes: closing the window will exit the app.");
    });
}

fn try_spawn(first: bool) -> bool {
    match (PimTray { icon: argb_icon() }).spawn() {
        Ok(handle) => {
            ICON_ADDED.store(true, Ordering::SeqCst);
            if let Ok(mut slot) = HANDLE.lock() {
                *slot = Some(handle);
            }
            crate::pimlog::info("Tray icon added (StatusNotifierItem; left click: show window, right click: menu).");
            true
        }
        Err(error) => {
            if first {
                crate::pimlog::warn(format!("Tray icon not available yet ({error}); retrying in the background. Until then closing the window exits the app."));
            }
            false
        }
    }
}

/// Remove the tray icon.
pub fn shutdown() {
    if let Some(handle) = HANDLE.lock().ok().and_then(|mut g| g.take()) {
        handle.shutdown().wait();
    }
    ICON_ADDED.store(false, Ordering::SeqCst);
}

/// `--tray-selftest`: true when the tray icon is registered.
pub fn tray_window_exists() -> bool {
    is_running()
}

/// Visibility of the main window as far as this app knows (for self-tests and logging).
pub fn main_window_visible() -> bool {
    !is_hidden()
}
