//! True immersive fullscreen (auto-hiding status + navigation bars).
//!
//! The previous implementation only did *edge-to-edge*: it used the `LAYOUT_*`
//! system-UI flags, which let the surface draw **behind** the bars but kept the
//! bars visible and, crucially, kept their touch regions active — so the bars
//! still covered/intercepted taps on toolbar buttons. This module actually
//! HIDES both bars with sticky behaviour, so they retract automatically and
//! only appear transiently when the user swipes in from the edge.
//!
//! Two layers, both best-effort (a failed JNI call never crashes the app):
//!
//! 1. Native window flags via `AndroidApp::set_window_flags` so the surface is
//!    not letterboxed and spans the whole display.
//! 2. JNI on the live `Window`/`DecorView`:
//!    - API 30+: `WindowInsetsController.hide(STATUS_BARS | NAVIGATION_BARS)`
//!      plus `setSystemBarsBehavior(BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE)`.
//!    - API < 30: `View.setSystemUiVisibility(FULLSCREEN | HIDE_NAVIGATION |
//!      LAYOUT_* | IMMERSIVE_STICKY)`.
//!
//! Timing matters: `setSystemUiVisibility` / `InsetsController.hide()` applied
//! before the DecorView is attached to the window are silently reset. So a
//! small keeper thread waits for `View.isAttachedToWindow()`, applies the hide,
//! reinforces it once after focus settles, then keeps a low-frequency watchdog
//! that re-hides the bars if the system restores them. The watchdog stops when
//! a new `android_main` starts (rotation / multi-window recreates the app).

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use winit::platform::android::activity::{AndroidApp, WindowManagerFlags};

use crate::android::jni_call;

// View.SYSTEM_UI_FLAG_* values (AOSP).
const SYSTEM_UI_FLAG_HIDE_NAVIGATION: i32 = 0x00000002;
const SYSTEM_UI_FLAG_FULLSCREEN: i32 = 0x00000004;
const SYSTEM_UI_FLAG_LAYOUT_STABLE: i32 = 0x00000100;
const SYSTEM_UI_FLAG_LAYOUT_HIDE_NAVIGATION: i32 = 0x00000200;
const SYSTEM_UI_FLAG_LAYOUT_FULLSCREEN: i32 = 0x00000400;
const SYSTEM_UI_FLAG_IMMERSIVE_STICKY: i32 = 0x00001000;

// WindowInsets.Type: statusBars() = 1, navigationBars() = 2 → both = 3.
const INSETS_STATUS_AND_NAV: i32 = 1 | 2;
// WindowInsetsController.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE = 2.
const BARS_BEHAVIOR_TRANSIENT_SWIPE: i32 = 2;

/// Incremented on every `android_main`; a keeper whose generation no longer
/// matches exits, so rotation/recreation never stacks multiple watchdogs.
static GENERATION: AtomicU64 = AtomicU64::new(0);

/// Current Android SDK version, or 0 when the JNI lookup fails.
fn sdk_int() -> i32 {
    jni_call(|env, _| env.get_static_field(jni::jni_str!("android/os/Build$VERSION"), jni::jni_str!("SDK_INT"), jni::jni_sig!("I"))?.i())
        .unwrap_or(0)
}

/// Apply the immersive hide once. Returns Some(true) only when the DecorView
/// is attached and the calls went through; Some(false) means "too early, view
/// not attached yet"; None means a JNI error (exception already cleared).
fn apply_immersive() -> Option<bool> {
    let sdk = sdk_int();
    jni_call(|env, activity| {
        let window = env.call_method(activity, jni::jni_str!("getWindow"), jni::jni_sig!("()Landroid/view/Window;"), &[])?.l()?;
        let decor = env.call_method(&window, jni::jni_str!("getDecorView"), jni::jni_sig!("()Landroid/view/View;"), &[])?.l()?;

        // Don't bother until the view hierarchy is live; otherwise the flags
        // get reset when the window attaches.
        let attached = env.call_method(&decor, jni::jni_str!("isAttachedToWindow"), jni::jni_sig!("()Z"), &[])?.z()?;
        if !attached {
            return Ok(false);
        }

        // Transparent bars so transient reveal doesn't flash a solid slab.
        env.call_method(&window, jni::jni_str!("setStatusBarColor"), jni::jni_sig!("(I)V"), &[0i32.into()])?;
        env.call_method(&window, jni::jni_str!("setNavigationBarColor"), jni::jni_sig!("(I)V"), &[0i32.into()])?;

        if sdk >= 30 {
            // Content spans the display; bars are hidden and reappear only as
            // transient overlays on an edge swipe, then auto-retract.
            env.call_method(&window, jni::jni_str!("setDecorFitsSystemWindows"), jni::jni_sig!("(Z)V"), &[false.into()])?;
            let controller = env.call_method(&window, jni::jni_str!("getInsetsController"), jni::jni_sig!("()Landroid/view/WindowInsetsController;"), &[])?.l()?;
            env.call_method(&controller, jni::jni_str!("hide"), jni::jni_sig!("(I)V"), &[INSETS_STATUS_AND_NAV.into()])?;
            env.call_method(&controller, jni::jni_str!("setSystemBarsBehavior"), jni::jni_sig!("(I)V"), &[BARS_BEHAVIOR_TRANSIENT_SWIPE.into()])?;
        } else {
            if sdk >= 29 {
                env.call_method(&window, jni::jni_str!("setNavigationBarContrastEnforced"), jni::jni_sig!("(Z)V"), &[false.into()])?;
            }
            let flags = SYSTEM_UI_FLAG_FULLSCREEN
                | SYSTEM_UI_FLAG_HIDE_NAVIGATION
                | SYSTEM_UI_FLAG_LAYOUT_STABLE
                | SYSTEM_UI_FLAG_LAYOUT_FULLSCREEN
                | SYSTEM_UI_FLAG_LAYOUT_HIDE_NAVIGATION
                | SYSTEM_UI_FLAG_IMMERSIVE_STICKY;
            env.call_method(&decor, jni::jni_str!("setSystemUiVisibility"), jni::jni_sig!("(I)V"), &[flags.into()])?;
        }

        Ok(true)
    })
}

fn keeper(generation: u64) {
    let alive = || GENERATION.load(Ordering::Relaxed) == generation;

    // Phase 1: wait for the DecorView to attach, retrying briefly.
    let deadline = Instant::now() + Duration::from_secs(12);
    let mut applied = false;
    while Instant::now() < deadline && alive() {
        match apply_immersive() {
            Some(true) => {
                applied = true;
                log::info!("niveta-android: immersive fullscreen enabled");
                break;
            }
            _ => std::thread::sleep(Duration::from_millis(250)),
        }
    }
    if !applied {
        log::warn!("niveta-android: DecorView never attached; immersive not applied");
        return;
    }

    // Phase 2: reinforce once after window focus settles, then a slow watchdog
    // in case the system restores the bars (focus changes, multi-window, ...).
    std::thread::sleep(Duration::from_millis(1000));
    let _ = apply_immersive();

    while alive() {
        std::thread::sleep(Duration::from_secs(5));
        if !alive() {
            break;
        }
        let _ = apply_immersive();
    }
}

/// Best-effort immersive fullscreen setup. Called from `android_main` after
/// the JNI bridge is live. Native flags are applied synchronously; the JNI
/// hide runs on a keeper thread once the window is actually attached.
pub fn setup(app: &AndroidApp) {
    // Set the native FULLSCREEN window flag (the previous code only used
    // LAYOUT_* flags, which draw behind the bars but never hide them).
    // LAYOUT_NO_LIMITS/IN_SCREEN let the surface span the entire display.
    app.set_window_flags(
        WindowManagerFlags::FULLSCREEN
            | WindowManagerFlags::LAYOUT_NO_LIMITS
            | WindowManagerFlags::LAYOUT_IN_SCREEN,
        WindowManagerFlags::FORCE_NOT_FULLSCREEN,
    );

    let generation = GENERATION.fetch_add(1, Ordering::Relaxed) + 1;
    let name = format!("niveta-immersive-{generation}");
    if std::thread::Builder::new().name(name).spawn(move || keeper(generation)).is_err() {
        log::warn!("niveta-android: could not start immersive keeper thread");
    }
}
