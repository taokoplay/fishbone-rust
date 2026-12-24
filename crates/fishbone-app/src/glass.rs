//! macOS-only window glass background.
//!
//! GPUI's own `WindowBackgroundAppearance::Blurred` uses an `NSVisualEffectView`
//! subclass and strips its tint layer. On macOS 27 that path did not show a
//! backdrop at all in our app (the window area became white), so we borrow the
//! approach from longbridge/gpui-kit PR #2440 (`window_glass/macos.rs`):
//!
//! - macOS 26+: create a native `NSGlassEffectView` (runtime class lookup, no
//!   new SDK required), add it below the GPUI rendered view, and switch the
//!   window to `WindowBackgroundAppearance::Transparent`.
//! - Older macOS: fall back to GPUI's Blurred window + a Sidebar-material
//!   `NSVisualEffectView` inserted below the GPUI view.
//!
//! `glass_active()` tells the shell whether the window-level glass is in use
//! (transparent root) or whether to draw the opaque dark fallback.

use std::ffi::CStr;
use std::sync::atomic::{AtomicBool, Ordering};

use gpui_kit::{Window, WindowBackgroundAppearance};
use objc2::ffi::object_getClassName;
use objc2::runtime::{AnyClass, AnyObject, Bool};
use objc2::{class, msg_send};
use objc2_core_graphics::CGColor;
use objc2_foundation::{NSRect, NSString};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

static GLASS_ACTIVE: AtomicBool = AtomicBool::new(false);

/// True when the native window glass is installed and the app shell should be
/// transparent to let it show through.
pub fn glass_active() -> bool {
    GLASS_ACTIVE.load(Ordering::Relaxed)
}

fn class_name(obj: *mut AnyObject) -> Option<&'static str> {
    unsafe {
        let name = object_getClassName(obj);
        if name.is_null() {
            return None;
        }
        CStr::from_ptr(name).to_str().ok()
    }
}

unsafe fn appearance(dark: bool) -> *mut AnyObject {
    let name = NSString::from_str(if dark {
        "NSAppearanceNameDarkAqua"
    } else {
        "NSAppearanceNameAqua"
    });
    msg_send![class!(NSAppearance), appearanceNamed: &*name]
}

#[allow(dead_code)]
unsafe fn glass_tint(dark: bool) -> *mut AnyObject {
    if dark {
        msg_send![
            class!(NSColor),
            colorWithSRGBRed: 0.07f64,
            green: 0.07f64,
            blue: 0.08f64,
            alpha: 0.62f64
        ]
    } else {
        msg_send![
            class!(NSColor),
            colorWithSRGBRed: 1.0f64,
            green: 1.0f64,
            blue: 1.0f64,
            alpha: 0.55f64
        ]
    }
}

/// Returns the contentView + GPUI rendered view of the given GPUI window.
unsafe fn window_views(window: &Window) -> Option<(*mut AnyObject, *mut AnyObject)> {
    let handle = HasWindowHandle::window_handle(window).ok()?;
    let RawWindowHandle::AppKit(appkit) = handle.as_raw() else {
        return None;
    };
    let ns_view = appkit.ns_view.as_ptr() as *mut AnyObject;
    if ns_view.is_null() {
        return None;
    }
    let ns_window: *mut AnyObject = msg_send![ns_view, window];
    if ns_window.is_null() {
        return None;
    }
    let content: *mut AnyObject = msg_send![ns_window, contentView];
    if content.is_null() {
        return None;
    }
    Some((content, ns_view))
}

/// Installs (or refreshes) the macOS 26+ `NSGlassEffectView` background.
///
/// Important: NSGlassEffectView must be the window's **contentView** (full
/// replacement, then re-add the GPUI NSView on top). Merely adding it as a
/// subview below the GPUI view rendered nothing in our test — the same approach
/// used by manaflow-ai/cmux's macOS 26 glass implementation.
///
/// Returns `true` when the glass view is in place and the window is transparent.
#[allow(dead_code)]
pub fn install_glass(window: &mut Window, dark: bool) -> bool {
    let Some(glass_class) = AnyClass::get(c"NSGlassEffectView") else {
        GLASS_ACTIVE.store(false, Ordering::Relaxed);
        return false;
    };
    let Some((content, gpui_view)) = (unsafe { window_views(window) }) else {
        GLASS_ACTIVE.store(false, Ordering::Relaxed);
        return false;
    };

    // Transparent (not Blurred): GPUI will make the window non-opaque and its
    // Metal layer transparent; NSGlassEffectView supplies the window glass.
    window.set_background_appearance(WindowBackgroundAppearance::Transparent);

    unsafe {
        let appearance = appearance(dark);
        let ns_window: *mut AnyObject = msg_send![gpui_view, window];
        let _: () = msg_send![ns_window, setAppearance: appearance];

        // Already installed as contentView: refresh appearance + ensure the
        // GPUI view is still on top of the glass.
        if class_name(content) == Some("NSGlassEffectView") {
            let _: () = msg_send![content, setAppearance: appearance];
            let _: () = msg_send![content, setTintColor: glass_tint(dark)];
            GLASS_ACTIVE.store(true, Ordering::Relaxed);
            return true;
        }

        let frame: NSRect = msg_send![content, bounds];
        let glass: *mut AnyObject = msg_send![glass_class, new];
        if glass.is_null() {
            GLASS_ACTIVE.store(false, Ordering::Relaxed);
            return false;
        }
        let _: () = msg_send![glass, setWantsLayer: Bool::YES];
        let _: () = msg_send![glass, setFrame: frame];
        // NSViewWidthSizable | NSViewHeightSizable
        let _: () = msg_send![glass, setAutoresizingMask: 18usize];
        // NSGlassEffectViewStyleRegular = 0
        let _: () = msg_send![glass, setStyle: 0isize];
        let _: () = msg_send![glass, setCornerRadius: 0.0f64];
        let _: () = msg_send![glass, setAppearance: appearance];
        let _: () = msg_send![glass, setTintColor: glass_tint(dark)];

        // Mirror cmux's macOS 26 window glass: replace contentView with the
        // NSGlassEffectView, then re-add the *original* content view (which
        // hosts GPUIView) on top. Its backing layer must be clear, otherwise
        // it paints an opaque white sheet over the glass.
        let _: () = msg_send![content, setWantsLayer: Bool::YES];
        let _: () = msg_send![content, setAutoresizingMask: 18usize];
        let _: () = msg_send![content, setFrame: frame];
        let layer: *mut AnyObject = msg_send![content, layer];
        if !layer.is_null() {
            let clear: *mut AnyObject = msg_send![class!(NSColor), clearColor];
            let cg: *mut CGColor = msg_send![clear, CGColor];
            let _: () = msg_send![layer, setBackgroundColor: cg];
            let _: () = msg_send![layer, setOpaque: Bool::NO];
        }
        let gpui_layer: *mut AnyObject = msg_send![gpui_view, layer];
        if !gpui_layer.is_null() {
            let clear: *mut AnyObject = msg_send![class!(NSColor), clearColor];
            let cg: *mut CGColor = msg_send![clear, CGColor];
            let _: () = msg_send![gpui_layer, setBackgroundColor: cg];
            let _: () = msg_send![gpui_layer, setOpaque: Bool::NO];
        }
        let _: () = msg_send![ns_window, setContentView: glass];
        let _: () = msg_send![glass, setFrame: frame];
        // NSGlassEffectView.contentView embeds the host inside the glass effect
        // (AppKit test: plain addSubview was fine for a tiny label, but the GPUI
        // host needs the special contentView slot).
        let _: () = msg_send![glass, setContentView: content];
        let _: () = msg_send![content, setFrame: frame];
        let _: () = msg_send![glass, release];
    }

    GLASS_ACTIVE.store(true, Ordering::Relaxed);
    true
}

/// Installs the "third effect" from the pure AppKit comparison: an
/// `NSVisualEffectView` with `Sidebar` material as the window's contentView,
/// with the original content view (GPUIView host) re-added on top.
///
/// The pure AppKit test (same macOS 27) rendered this successfully; the GPUI
/// integration must mirror it exactly: effect view as window.contentView,
/// host as a subview above it, host layer clear/non-opaque.
pub fn install_sidebar_glass(window: &mut Window, dark: bool) -> bool {
    let Some((content, gpui_view)) = (unsafe { window_views(window) }) else {
        GLASS_ACTIVE.store(false, Ordering::Relaxed);
        return false;
    };
    window.set_background_appearance(WindowBackgroundAppearance::Transparent);

    unsafe {
        let appearance = appearance(dark);
        let ns_window: *mut AnyObject = msg_send![gpui_view, window];
        let _: () = msg_send![ns_window, setAppearance: appearance];

        if class_name(content) == Some("NSVisualEffectView") {
            let _: () = msg_send![content, setAppearance: appearance];
            let _: () = msg_send![content, setMaterial: 7isize];
            GLASS_ACTIVE.store(true, Ordering::Relaxed);
            return true;
        }

        let frame: NSRect = msg_send![content, bounds];
        let effect: *mut AnyObject = msg_send![class!(NSVisualEffectView), alloc];
        let effect: *mut AnyObject = msg_send![effect, initWithFrame: frame];
        if effect.is_null() {
            GLASS_ACTIVE.store(false, Ordering::Relaxed);
            return false;
        }
        // NSVisualEffectMaterialSidebar = 7
        // NSVisualEffectBlendingModeBehindWindow = 0
        // NSVisualEffectStateActive = 1
        let _: () = msg_send![effect, setMaterial: 7isize];
        let _: () = msg_send![effect, setBlendingMode: 0isize];
        let _: () = msg_send![effect, setState: 1isize];
        let _: () = msg_send![effect, setWantsLayer: Bool::YES];
        let _: () = msg_send![effect, setAutoresizingMask: 18usize];
        let _: () = msg_send![effect, setAppearance: appearance];

        // Original GPUI host view: clear + non-opaque backing layer so the
        // sidebar material below is visible through its transparent areas.
        let _: () = msg_send![content, setWantsLayer: Bool::YES];
        let _: () = msg_send![content, setAutoresizingMask: 18usize];
        let _: () = msg_send![content, setFrame: frame];
        let layer: *mut AnyObject = msg_send![content, layer];
        if !layer.is_null() {
            let clear: *mut AnyObject = msg_send![class!(NSColor), clearColor];
            let cg: *mut CGColor = msg_send![clear, CGColor];
            let _: () = msg_send![layer, setBackgroundColor: cg];
            let _: () = msg_send![layer, setOpaque: Bool::NO];
        }
        let gpui_layer: *mut AnyObject = msg_send![gpui_view, layer];
        if !gpui_layer.is_null() {
            let clear: *mut AnyObject = msg_send![class!(NSColor), clearColor];
            let cg: *mut CGColor = msg_send![clear, CGColor];
            let _: () = msg_send![gpui_layer, setBackgroundColor: cg];
            let _: () = msg_send![gpui_layer, setOpaque: Bool::NO];
        }

        // Same order as the pure AppKit test: add host to the effect view,
        // then make the effect view the window's contentView.
        let _: () = msg_send![effect, addSubview: content];
        let _: () = msg_send![ns_window, setContentView: effect];
        let _: () = msg_send![effect, setFrame: frame];
        let _: () = msg_send![effect, release];
    }

    GLASS_ACTIVE.store(true, Ordering::Relaxed);
    true
}

// ── older macOS fallback: GPUI Blurred + Sidebar-material NSVisualEffectView ──

/// Adds the tinted Sidebar-material view to the app's GPUI window.
#[allow(dead_code)]
pub fn install_tinted_glass(dark: bool) {
    GLASS_ACTIVE.store(false, Ordering::Relaxed);
    unsafe {
        let appearance = appearance(dark);
        let desired_material: isize = if dark { 2 } else { 7 }; // Dark / Sidebar
        let app: *mut AnyObject = msg_send![class!(NSApplication), sharedApplication];
        if app.is_null() {
            return;
        }
        let windows: *mut AnyObject = msg_send![app, windows];
        if windows.is_null() {
            return;
        }
        let count: usize = msg_send![windows, count];
        for i in 0..count {
            let window: *mut AnyObject = msg_send![windows, objectAtIndex: i];
            if window.is_null() {
                continue;
            }
            let content: *mut AnyObject = msg_send![window, contentView];
            if content.is_null() {
                continue;
            }
            let subviews: *mut AnyObject = msg_send![content, subviews];
            if subviews.is_null() {
                continue;
            }
            let n: usize = msg_send![subviews, count];
            let mut has_blur = false;
            let mut already = false;
            let mut metal_view: *mut AnyObject = std::ptr::null_mut();
            let mut blur_view: *mut AnyObject = std::ptr::null_mut();
            let mut tint_view: *mut AnyObject = std::ptr::null_mut();
            for j in 0..n {
                let view: *mut AnyObject = msg_send![subviews, objectAtIndex: j];
                if view.is_null() {
                    continue;
                }
                match class_name(view) {
                    Some("BlurredView") => {
                        has_blur = true;
                        blur_view = view;
                    }
                    Some("NSVisualEffectView") => {
                        already = true;
                        tint_view = view;
                    }
                    Some(_) if metal_view.is_null() => metal_view = view,
                    _ => {}
                }
            }
            if !has_blur {
                continue;
            }
            let _: () = msg_send![window, setAppearance: appearance];
            if !blur_view.is_null() {
                let _: () = msg_send![blur_view, setAppearance: appearance];
            }
            if already {
                if !tint_view.is_null() {
                    let _: () = msg_send![tint_view, setAppearance: appearance];
                    let _: () = msg_send![tint_view, setMaterial: desired_material];
                }
                continue;
            }

            let frame: NSRect = msg_send![content, bounds];
            let view: *mut AnyObject = msg_send![class!(NSVisualEffectView), alloc];
            let view: *mut AnyObject = msg_send![view, initWithFrame: frame];
            if view.is_null() {
                continue;
            }
            let _: () = msg_send![view, setMaterial: desired_material];
            let _: () = msg_send![view, setBlendingMode: 0isize];
            let _: () = msg_send![view, setState: 1isize];
            let _: () = msg_send![view, setAutoresizingMask: 18usize];
            let _: () = msg_send![view, setAppearance: appearance];
            let target: *mut AnyObject = if metal_view.is_null() {
                std::ptr::null_mut()
            } else {
                metal_view
            };
            if target.is_null() {
                let _: () = msg_send![
                    content,
                    addSubview: view,
                    positioned: -1isize,
                    relativeTo: std::ptr::null_mut::<AnyObject>()
                ];
            } else {
                let _: () = msg_send![
                    content,
                    addSubview: view,
                    positioned: -1isize,
                    relativeTo: target
                ];
            }
            let _: () = msg_send![view, release];
        }
    }
}
