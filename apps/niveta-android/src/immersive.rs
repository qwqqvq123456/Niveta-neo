//! Edge-to-edge (immersive) system bars for Android 15/16/17.
//!
//! Niveta is a full-screen surface app: its egui chrome is drawn by Rust, so
//! content should extend under the translucent status bar and gesture nav bar
//! instead of being boxed in by opaque system decor. From Android 15 (API 35)
//! the platform enforces edge-to-edge *only* for apps that target SDK 35+;
//! Niveta targets a lower SDK, so without help the bars stay opaque and the
//! surface is inset — the "bars not immersive" symptom on Android 17.
//!
//! We do two complementary things, both best-effort (a failed JNI call never
//! crashes the app):
//!
//! 1. Native window flags via `AndroidApp::set_window_flags`: `LAYOUT_NO_LIMITS`
//!    lets the surface extend behind the system bars, `LAYOUT_IN_SCREEN` keeps
//!    it anchored to the whole screen, and we drop `FORCE_NOT_FULLSCREEN`.
//! 2. JNI calls on the live `Window`/`DecorView` to make both bars transparent
//!    and stop the three-button nav bar scrim:
//!    - `Window.setStatusBarColor(Color.TRANSPARENT)`
//!    - `Window.setNavigationBarColor(Color.TRANSPARENT)`
//!    - `Window.setNavigationBarContrastEnforced(false)` (API 29+)
//!    - `Window.setDecorFitsSystemWindows(false)` (API 30+), with a
//!      `View.setSystemUiVisibility(...)` fallback for older APIs.
//!
//! The status/nav bar *icons* are left to the system's dynamic contrast (dark
//! icons on light backgrounds and vice versa), which Android manages itself
//! for transparent bars since API 29. No Java source is added to the build:
//! every call goes through the existing JNI bridge in `android.rs`.

use winit::platform::android::activity::{AndroidApp, WindowManagerFlags};

use crate::android::jni_call;

/// View.SYSTEM_UI_FLAG_LAYOUT_STABLE | LAYOUT_FULLSCREEN | LAYOUT_HIDE_NAVIGATION.
/// Laying out behind the bars without actually hiding them — the classic
/// pre-API-30 way to request edge-to-edge.
const SYSTEM_UI_FLAG_LAYOUT_STABLE: i32 = 0x00000100;
const SYSTEM_UI_FLAG_LAYOUT_FULLSCREEN: i32 = 0x00000400;
const SYSTEM_UI_FLAG_LAYOUT_HIDE_NAVIGATION: i32 = 0x00000200;
/// Android 11+ keeps immersive sticky nav visible but "contrast-enforced" off.
const SYSTEM_UI_FLAG_IMMERSIVE_STICKY: i32 = 0x00001000;

/// Current Android SDK version, or 0 when the JNI lookup fails.
fn sdk_int() -> i32 {
    jni_call(|env, _| env.get_static_field(jni::jni_str!("android/os/Build$VERSION"), jni::jni_str!("SDK_INT"), jni::jni_sig!("I"))?.i())
        .unwrap_or(0)
}

/// Best-effort edge-to-edge setup. Called once from `android_main`, after the
/// JNI bridge is live and before eframe creates the surface.
pub fn setup(app: &AndroidApp) {
    // 1. Native flags: the surface may draw under the system decor.
    app.set_window_flags(
        WindowManagerFlags::LAYOUT_NO_LIMITS | WindowManagerFlags::LAYOUT_IN_SCREEN,
        WindowManagerFlags::FORCE_NOT_FULLSCREEN,
    );

    let sdk = sdk_int();
    // 2. Window/DecorView colours + insets, all through JNI.
    let applied = jni_call(|env, activity| {
        let window = env.call_method(activity, jni::jni_str!("getWindow"), jni::jni_sig!("()Landroid/view/Window;"), &[])?.l()?;

        // Transparent status + navigation bars.
        env.call_method(&window, jni::jni_str!("setStatusBarColor"), jni::jni_sig!("(I)V"), &[0i32.into()])?;
        env.call_method(&window, jni::jni_str!("setNavigationBarColor"), jni::jni_sig!("(I)V"), &[0i32.into()])?;

        // Drop the translucent scrim Android puts behind the 3-button nav bar
        // (API 29+). Gesture nav is already transparent.
        if sdk >= 29 {
            env.call_method(&window, jni::jni_str!("setNavigationBarContrastEnforced"), jni::jni_sig!("(Z)V"), &[false.into()])?;
        }

        let decor = env.call_method(&window, jni::jni_str!("getDecorView"), jni::jni_sig!("()Landroid/view/View;"), &[])?.l()?;

        if sdk >= 30 {
            // Modern API: lay out behind system bars.
            env.call_method(&window, jni::jni_str!("setDecorFitsSystemWindows"), jni::jni_sig!("(Z)V"), &[false.into()])?;
        } else {
            // Legacy fallback: flag the decor to lay out under the bars.
            let flags = SYSTEM_UI_FLAG_LAYOUT_STABLE | SYSTEM_UI_FLAG_LAYOUT_FULLSCREEN | SYSTEM_UI_FLAG_LAYOUT_HIDE_NAVIGATION | SYSTEM_UI_FLAG_IMMERSIVE_STICKY;
            env.call_method(&decor, jni::jni_str!("setSystemUiVisibility"), jni::jni_sig!("(I)V"), &[flags.into()])?;
        }

        Ok(())
    });

    match applied {
        Some(()) => log::info!("niveta-android: edge-to-edge bars enabled (SDK {sdk})"),
        None => log::warn!("niveta-android: could not set edge-to-edge bars; falling back to system decor"),
    }
}
