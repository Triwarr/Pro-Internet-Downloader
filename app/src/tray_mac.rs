//! Pro Internet Manager (macOS): menu bar icon, Dock behaviour and single-instance guard.
//!
//! - Menu bar icon with "Open Pro Internet Manager" and "Exit" (crate `tray-icon`).
//! - Hidden: the main window is ordered out and the Dock icon goes away (activation policy
//!   "accessory"); progress windows still open. Shown: a regular app again.
//! - Opening the app again (Finder, Launchpad, `open`) sends the running copy a "reopen" Apple
//!   event, which shows the window. A copy that is started directly finds the lock file taken,
//!   asks the running copy to show its window through a Unix socket, and quits.
//!
//! AppKit may only be used on the main thread: `start`, `tick`, `hide` and `shutdown` are called
//! there; `show_main` can be called from any thread and is finished by the next `tick`.

use std::cell::RefCell;
use std::fs::File;
use std::io::{Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject, NSObjectProtocol};
use objc2::{MainThreadMarker, MainThreadOnly, class, define_class, msg_send, sel};
use objc2_app_kit::{NSApplication, NSApplicationActivationPolicy};
use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder};

static ICON_ADDED: AtomicBool = AtomicBool::new(false);
static HIDDEN: AtomicBool = AtomicBool::new(false);
static SHOW_REQUESTED: AtomicBool = AtomicBool::new(false);
static EXIT_REQUESTED: AtomicBool = AtomicBool::new(false);
static CTX: OnceLock<egui::Context> = OnceLock::new();
static LOCK: OnceLock<File> = OnceLock::new();

thread_local! {
    static TRAY: RefCell<Option<(TrayIcon, Retained<ReopenHandler>)>> = const { RefCell::new(None) };
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "PimReopenHandler"]
    struct ReopenHandler;

    impl ReopenHandler {
        #[unsafe(method(handleReopen:withReplyEvent:))]
        fn handle_reopen(&self, _event: &AnyObject, _reply: &AnyObject) {
            crate::pimlog::info("Opened again: showing the window.");
            show_main();
        }
    }

    unsafe impl NSObjectProtocol for ReopenHandler {}
);

/// 0.6.0: magnet links and .torrent files that macOS hands to this app.
static LINKS: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "PimLinkHandler"]
    struct LinkHandler;

    impl LinkHandler {
        /// The handlers must be set at this moment: later than AppKit sets its own, and before
        /// the event that started the app arrives.
        #[unsafe(method(willFinishLaunching:))]
        fn will_finish_launching(&self, _notification: &AnyObject) {
            let class = |c: &[u8; 4]| u32::from_be_bytes(*c);
            unsafe {
                let manager: Retained<AnyObject> = msg_send![class!(NSAppleEventManager), sharedAppleEventManager];
                let _: () = msg_send![&*manager, setEventHandler: self, andSelector: sel!(handleLink:withReplyEvent:), forEventClass: class(b"GURL"), andEventID: class(b"GURL")];
                let _: () = msg_send![&*manager, setEventHandler: self, andSelector: sel!(handleFiles:withReplyEvent:), forEventClass: class(b"aevt"), andEventID: class(b"odoc")];
            }
        }

        #[unsafe(method(handleLink:withReplyEvent:))]
        fn handle_link(&self, event: &AnyObject, _reply: &AnyObject) {
            unsafe {
                let direct: Option<Retained<AnyObject>> = msg_send![event, paramDescriptorForKeyword: u32::from_be_bytes(*b"----")];
                let text: Option<Retained<AnyObject>> = direct.and_then(|d| msg_send![&*d, stringValue]);
                if let Some(link) = text.and_then(|t| rust_string(&t)) {
                    opened(link);
                }
            }
        }

        #[unsafe(method(handleFiles:withReplyEvent:))]
        fn handle_files(&self, event: &AnyObject, _reply: &AnyObject) {
            unsafe {
                let direct: Option<Retained<AnyObject>> = msg_send![event, paramDescriptorForKeyword: u32::from_be_bytes(*b"----")];
                let Some(list) = direct else { return };
                let count: isize = msg_send![&*list, numberOfItems];
                for i in 1..=count {
                    let item: Option<Retained<AnyObject>> = msg_send![&*list, descriptorAtIndex: i];
                    let url: Option<Retained<AnyObject>> = item.and_then(|d| msg_send![&*d, fileURLValue]);
                    let path: Option<Retained<AnyObject>> = url.and_then(|u| msg_send![&*u, path]);
                    if let Some(path) = path.and_then(|p| rust_string(&p)) {
                        opened(path);
                    }
                }
            }
        }
    }

    unsafe impl NSObjectProtocol for LinkHandler {}
);

/// Text of an NSString.
unsafe fn rust_string(text: &AnyObject) -> Option<String> {
    let bytes: *const std::ffi::c_char = unsafe { msg_send![text, UTF8String] };
    (!bytes.is_null()).then(|| unsafe { std::ffi::CStr::from_ptr(bytes) }.to_string_lossy().into_owned())
}

fn opened(link: String) {
    LINKS.lock().unwrap_or_else(|e| e.into_inner()).push(link);
    show_main();
}

pub fn take_links() -> Vec<String> {
    std::mem::take(&mut *LINKS.lock().unwrap_or_else(|e| e.into_inner()))
}

/// Called before the window is made.
pub fn listen_for_links() {
    let Some(mtm) = MainThreadMarker::new() else { return };
    let this = LinkHandler::alloc(mtm).set_ivars(());
    unsafe {
        let this: Retained<LinkHandler> = msg_send![super(this), init];
        let center: Retained<AnyObject> = msg_send![class!(NSNotificationCenter), defaultCenter];
        let name = objc2_app_kit::NSApplicationWillFinishLaunchingNotification;
        let _: () = msg_send![&*center, addObserver: &*this, selector: sel!(willFinishLaunching:), name: name, object: std::ptr::null::<AnyObject>()];
        // Needed until the app ends.
        std::mem::forget(this);
    }
}

/// Makes this the app for magnet links and .torrent files.
pub fn default_app() -> Result<(), String> {
    #[link(name = "CoreServices", kind = "framework")]
    unsafe extern "C" {
        fn LSSetDefaultHandlerForURLScheme(scheme: *const AnyObject, app: *const AnyObject) -> i32;
        fn LSSetDefaultRoleHandlerForContentType(kind: *const AnyObject, role: u32, app: *const AnyObject) -> i32;
    }
    // SAFETY: NSString and CFString are the same type for the system; the strings live long enough.
    let results = unsafe {
        let text = |s: &std::ffi::CStr| -> Retained<AnyObject> { msg_send![class!(NSString), stringWithUTF8String: s.as_ptr()] };
        let app = text(&std::ffi::CString::new(crate::platform::MAC_BUNDLE_ID).unwrap());
        [LSSetDefaultHandlerForURLScheme(&*text(c"magnet"), &*app), LSSetDefaultRoleHandlerForContentType(&*text(c"org.bittorrent.torrent"), u32::MAX, &*app)]
    };
    match results.iter().find(|r| **r != 0) {
        None => Ok(()),
        Some(code) => Err(format!("macOS refused it (error {code}); is the app in the Applications folder?")),
    }
}

impl ReopenHandler {
    /// Handles the Apple event 'aevt' / 'rapp' (reopen application).
    fn install(mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(());
        let this: Retained<Self> = unsafe { msg_send![super(this), init] };
        unsafe {
            let manager: Retained<AnyObject> = msg_send![class!(NSAppleEventManager), sharedAppleEventManager];
            let _: () = msg_send![
                &*manager,
                setEventHandler: &*this,
                andSelector: sel!(handleReopen:withReplyEvent:),
                forEventClass: u32::from_be_bytes(*b"aevt"),
                andEventID: u32::from_be_bytes(*b"rapp"),
            ];
        }
        this
    }
}

/// Lock file and socket in the per-user temporary folder (short path: sockets allow 104 bytes).
fn instance_file(extension: &str) -> PathBuf {
    std::env::temp_dir().join(format!("pim-{}.{extension}", crate::api_port()))
}

/// Single instance: returns false when another (non-demo) instance already runs.
/// The running instance is asked to show its window.
pub fn acquire_single_instance() -> bool {
    let file = match File::options().create(true).truncate(false).write(true).open(instance_file("lock")) {
        Ok(file) => file,
        Err(e) => {
            crate::pimlog::warn(format!("Single-instance lock file not available ({e}); continuing without it."));
            return true;
        }
    };
    let socket = instance_file("sock");
    match file.try_lock() {
        Ok(()) => {
            let _ = LOCK.set(file);
            let _ = std::fs::remove_file(&socket); // left behind by an earlier run
            match UnixListener::bind(&socket) {
                Ok(listener) => {
                    std::thread::spawn(move || {
                        for mut stream in listener.incoming().flatten() {
                            let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
                            let mut buf = [0u8; 16];
                            let n = stream.read(&mut buf).unwrap_or(0);
                            if &buf[..n] == b"show" {
                                crate::pimlog::info("Second start: showing the window of this instance.");
                                show_main();
                            }
                        }
                    });
                }
                Err(e) => crate::pimlog::warn(format!("Single-instance socket not available: {e}")),
            }
            true
        }
        Err(std::fs::TryLockError::WouldBlock) => {
            for _ in 0..30 {
                if let Ok(mut stream) = UnixStream::connect(&socket) {
                    let _ = stream.write_all(b"show");
                    crate::pimlog::info("Second start: asked the running instance to show its window; this instance exits.");
                    return false;
                }
                std::thread::sleep(Duration::from_millis(100));
            }
            crate::pimlog::warn("Another Pro Internet Manager instance runs but does not answer; this instance exits.");
            false
        }
        Err(std::fs::TryLockError::Error(e)) => {
            crate::pimlog::warn(format!("Single-instance lock failed ({e}); continuing without it."));
            true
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

fn set_dock_icon(visible: bool) {
    let Some(mtm) = MainThreadMarker::new() else { return };
    let app = NSApplication::sharedApplication(mtm);
    app.setActivationPolicy(if visible { NSApplicationActivationPolicy::Regular } else { NSApplicationActivationPolicy::Accessory });
    if visible {
        #[allow(deprecated)]
        app.activateIgnoringOtherApps(true);
    }
}

/// Hide the main window to the menu bar (called by the app on close / --minimized).
pub fn hide(ctx: &egui::Context) {
    HIDDEN.store(true, Ordering::SeqCst);
    ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
    set_dock_icon(false);
}

/// Show and focus the main window (any thread).
pub fn show_main() {
    HIDDEN.store(false, Ordering::SeqCst);
    SHOW_REQUESTED.store(true, Ordering::SeqCst);
    if let Some(ctx) = CTX.get() {
        ctx.send_viewport_cmd_to(egui::ViewportId::ROOT, egui::ViewportCommand::Visible(true));
        ctx.send_viewport_cmd_to(egui::ViewportId::ROOT, egui::ViewportCommand::Minimized(false));
        ctx.send_viewport_cmd_to(egui::ViewportId::ROOT, egui::ViewportCommand::Focus);
        ctx.request_repaint();
    }
}

/// Called every update on the main thread: the AppKit half of `show_main`.
pub fn tick() {
    if SHOW_REQUESTED.swap(false, Ordering::SeqCst) {
        set_dock_icon(true);
    }
}

/// Add the menu bar icon. The second argument (Win32 window handle) is unused on macOS.
pub fn start(ctx: egui::Context, _main_window: isize) {
    let _ = CTX.set(ctx);
    let Some(mtm) = MainThreadMarker::new() else {
        crate::pimlog::warn("Menu bar icon: not on the main thread; closing the window will exit the app.");
        return;
    };
    let build = || -> Result<TrayIcon, String> {
        let menu = Menu::new();
        let open = MenuItem::with_id("open", "Open Pro Internet Manager", true, None);
        let exit = MenuItem::with_id("exit", "Exit", true, None);
        menu.append_items(&[&open, &PredefinedMenuItem::separator(), &exit]).map_err(|e| e.to_string())?;
        let size = crate::theme::ICON_SIZE as u32;
        let icon = Icon::from_rgba(crate::theme::ICON_RGBA.to_vec(), size, size).map_err(|e| e.to_string())?;
        TrayIconBuilder::new().with_menu(Box::new(menu)).with_tooltip("Pro Internet Manager").with_icon(icon).build().map_err(|e| e.to_string())
    };
    MenuEvent::set_event_handler(Some(std::sync::Arc::new(|event: MenuEvent| match event.id().as_ref() {
        "open" => {
            crate::pimlog::info("Menu bar: Open Pro Internet Manager");
            show_main();
        }
        "exit" => {
            crate::pimlog::info("Menu bar: Exit requested");
            EXIT_REQUESTED.store(true, Ordering::SeqCst);
            if let Some(ctx) = CTX.get() {
                ctx.request_repaint();
            }
        }
        _ => {}
    })));
    match build() {
        Ok(tray) => {
            TRAY.with(|slot| *slot.borrow_mut() = Some((tray, ReopenHandler::install(mtm))));
            ICON_ADDED.store(true, Ordering::SeqCst);
            crate::pimlog::info("Menu bar icon added.");
        }
        Err(error) => crate::pimlog::warn(format!("Menu bar icon unavailable ({error}): closing the window will exit the app.")),
    }
}

/// Remove the menu bar icon.
pub fn shutdown() {
    TRAY.with(|slot| slot.borrow_mut().take());
    ICON_ADDED.store(false, Ordering::SeqCst);
    let _ = std::fs::remove_file(instance_file("sock"));
}

/// `--tray-selftest`: true when the menu bar icon exists.
pub fn tray_window_exists() -> bool {
    is_running()
}

/// Visibility of the main window as far as this app knows (for self-tests and logging).
pub fn main_window_visible() -> bool {
    !is_hidden()
}
