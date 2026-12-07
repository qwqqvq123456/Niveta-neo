//! True immersive fullscreen (auto-hiding status + navigation bars).
//!
//! Reliability rules learned the hard way:
//!  - The platform theme (manifest.yaml) hides the status bar from window
//!    creation, independent of JNI timing.
//!  - Each JNI operation MUST be its own `jni_call`. A single chained `?`
//!    means one rejected call (common on vendor ROMs) skips every later call —
//!    that left `setDecorFitsSystemWindows(false)` and `hide(nav)` un-applied.
//!  - Cover BOTH nav modes: the classic `setSystemUiVisibility` flags (3-button
//!    navigation) and `WindowInsetsController.hide()` (gesture navigation).
//!  - `isAttachedToWindow` is NOT a gate: on NativeActivity it can read false
//!    even while the surface is live. Just re-apply on a short keeper loop.

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use winit::platform::android::activity::{AndroidApp, WindowManagerFlags};

use crate::android::jni_call;

// android.view.View.SYSTEM_UI_FLAG_* (AOSP).
const HIDE_NAVIGATION: i32 = 0x00000002;
const FULLSCREEN: i32 = 0x00000004;
const LAYOUT_STABLE: i32 = 0x00000100;
const LAYOUT_HIDE_NAVIGATION: i32 = 0x00000200;
const LAYOUT_FULLSCREEN: i32 = 0x00000400;
const IMMERSIVE_STICKY: i32 = 0x00001000;

// android.view.WindowManager.LayoutParams flags.
const WM_FLAG_FULLSCREEN: i32 = 0x00000400;
const WM_FLAG_LAYOUT_NO_LIMITS: i32 = 0x00000200;
const WM_FLAG_LAYOUT_IN_SCREEN: i32 = 0x00000100;
const WM_FLAG_FORCE_NOT_FULLSCREEN: i32 = 0x00000800;

// WindowInsets.Type: statusBars = 1, navigationBars = 2 → both = 3.
const INSETS_STATUS_AND_NAV: i32 = 1 | 2;
// WindowInsetsController.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE = 2.
const BARS_BEHAVIOR_TRANSIENT_SWIPE: i32 = 2;

/// Incremented on every `android_main`; a keeper whose generation is stale
/// exits, so rotation / multi-window recreation never stacks watchdogs.
static GENERATION: AtomicU64 = AtomicU64::new(0);

fn sdk_int() -> i32 {
    jni_call(|env, _| env.get_static_field(jni::jni_str!("android/os/Build$VERSION"), jni::jni_str!("SDK_INT"), jni::jni_sig!("I"))?.i())
        .unwrap_or(0)
}

/// Native window flags: span the whole display, no letterbox. Done natively
/// at startup and again via JNI by the keeper (winit/eframe may reset them).
fn jni_window_flags() -> Option<()> {
    jni_call(|env, activity| {
        let window = env.call_method(activity, jni::jni_str!("getWindow"), jni::jni_sig!("()Landroid/view/Window;"), &[])?.l()?;
        let flags = WM_FLAG_FULLSCREEN | WM_FLAG_LAYOUT_NO_LIMITS | WM_FLAG_LAYOUT_IN_SCREEN;
        env.call_method(&window, jni::jni_str!("setFlags"), jni::jni_sig!("(II)V"), &[flags.into(), WM_FLAG_FORCE_NOT_FULLSCREEN.into()])?;
        Ok(())
    })
}

fn jni_transparent_bars() -> Option<()> {
    jni_call(|env, activity| {
        let window = env.call_method(activity, jni::jni_str!("getWindow"), jni::jni_sig!("()Landroid/view/Window;"), &[])?.l()?;
        env.call_method(&window, jni::jni_str!("setStatusBarColor"), jni::jni_sig!("(I)V"), &[0i32.into()])?;
        env.call_method(&window, jni::jni_str!("setNavigationBarColor"), jni::jni_sig!("(I)V"), &[0i32.into()])?;
        Ok(())
    })
}

/// The critical one for "status bar area has no content": let the decor view
/// lay out edge-to-edge instead of inset by the system bars.
fn jni_decor_fits_false(sdk: i32) -> Option<()> {
    if sdk < 30 {
        return None;
    }
    jni_call(|env, activity| {
        let window = env.call_method(activity, jni::jni_str!("getWindow"), jni::jni_sig!("()Landroid/view/Window;"), &[])?.l()?;
        env.call_method(&window, jni::jni_str!("setDecorFitsSystemWindows"), jni::jni_sig!("(Z)V"), &[false.into()])?;
        Ok(())
    })
}

/// Classic flags: edge-to-edge layout AND actually hide both bars. Works for
/// 3-button navigation and all pre-API-30 devices; harmless on newer ones.
fn jni_system_ui_visibility() -> Option<()> {
    jni_call(|env, activity| {
        let window = env.call_method(activity, jni::jni_str!("getWindow"), jni::jni_sig!("()Landroid/view/Window;"), &[])?.l()?;
        let decor = env.call_method(&window, jni::jni_str!("getDecorView"), jni::jni_sig!("()Landroid/view/View;"), &[])?.l()?;
        let flags = HIDE_NAVIGATION | FULLSCREEN | LAYOUT_STABLE | LAYOUT_FULLSCREEN | LAYOUT_HIDE_NAVIGATION | IMMERSIVE_STICKY;
        env.call_method(&decor, jni::jni_str!("setSystemUiVisibility"), jni::jni_sig!("(I)V"), &[flags.into()])?;
        Ok(())
    })
}

/// Let the surface extend into the display cutout (notch/punch-hole) and the
/// area where the status bar used to be. Without this, Android refuses to
/// render content in that strip and fills it with the window background — the
/// "status bar area has no content" symptom. SHORT_EDGES = 1 (API 27+).
fn jni_cutout_and_no_fits(sdk: i32) -> Option<()> {
    if sdk < 27 {
        return None;
    }
    jni_call(|env, activity| {
        let window = env.call_method(activity, jni::jni_str!("getWindow"), jni::jni_sig!("()Landroid/view/Window;"), &[])?.l()?;
        // WindowManager.LayoutParams lp = window.getAttributes();
        let lp = env.call_method(&window, jni::jni_str!("getAttributes"), jni::jni_sig!("()Landroid/view/WindowManager$LayoutParams;"), &[])?.l()?;
        // lp.layoutInDisplayCutoutMode = LAYOUT_IN_DISPLAY_CUTOUT_MODE_SHORT_EDGES (1)
        env.set_field(&lp, jni::jni_str!("layoutInDisplayCutoutMode"), jni::jni_sig!("I"), 1i32.into())?;
        env.call_method(&window, jni::jni_str!("setAttributes"), jni::jni_sig!("(Landroid/view/WindowManager$LayoutParams;)V"), &[(&lp).into()])?;
        // Also tell the decor view itself not to fit around system windows.
        let decor = env.call_method(&window, jni::jni_str!("getDecorView"), jni::jni_sig!("()Landroid/view/View;"), &[])?.l()?;
        env.call_method(&decor, jni::jni_str!("setFitsSystemWindows"), jni::jni_sig!("(Z)V"), &[false.into()])?;
        Ok(())
    })
}

/// Modern API: hide bars via InsetsController, transient on edge swipe.
fn jni_insets_hide(sdk: i32) -> Option<()> {
    if sdk < 30 {
        return None;
    }
    jni_call(|env, activity| {
        let window = env.call_method(activity, jni::jni_str!("getWindow"), jni::jni_sig!("()Landroid/view/Window;"), &[])?.l()?;
        let controller = env.call_method(&window, jni::jni_str!("getInsetsController"), jni::jni_sig!("()Landroid/view/WindowInsetsController;"), &[])?.l()?;
        env.call_method(&controller, jni::jni_str!("hide"), jni::jni_sig!("(I)V"), &[INSETS_STATUS_AND_NAV.into()])?;
        env.call_method(&controller, jni::jni_str!("setSystemBarsBehavior"), jni::jni_sig!("(I)V"), &[BARS_BEHAVIOR_TRANSIENT_SWIPE.into()])?;
        Ok(())
    })
}

/// Apply every immersive operation independently so one rejected call cannot
/// skip the rest. Returns true if at least one operation succeeded.
fn apply_immersive() -> bool {
    let sdk = sdk_int();
    let mut ok = false;
    ok |= jni_window_flags().is_some();
    ok |= jni_transparent_bars().is_some();
    ok |= jni_decor_fits_false(sdk).is_some();
    ok |= jni_cutout_and_no_fits(sdk).is_some();
    ok |= jni_system_ui_visibility().is_some();
    ok |= jni_insets_hide(sdk).is_some();
    ok
}

fn keeper(generation: u64) {
    let alive = || GENERATION.load(Ordering::Relaxed) == generation;
    let start = std::time::Instant::now();
    let mut announced = false;

    // Fast retries while the window is coming up, then a slow watchdog that
    // re-hides anything the system restores (focus changes, swipe, multi-window).
    while alive() {
        if apply_immersive() && !announced {
            log::info!("niveta-android: immersive fullscreen applied (SDK {})", sdk_int());
            announced = true;
        }
        let delay = if start.elapsed() < Duration::from_secs(10) {
            Duration::from_millis(250)
        } else {
            Duration::from_secs(3)
        };
        std::thread::sleep(delay);
    }
}

/// Best-effort immersive fullscreen setup from `android_main`.
pub fn setup(app: &AndroidApp) {
    // Native layer immediately (JNI keeper reinforces it once the window is up).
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
