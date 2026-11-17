//! The few things that differ between desktop, web and Android.

use bevy::prelude::*;
use bevy::window::WindowResolution;

/// Window settings for this platform (title and size are set by the caller).
pub fn window() -> Window {
    #[cfg(target_arch = "wasm32")]
    {
        Window {
            // Draw into the page's <canvas id="zrpg"> and follow its size.
            canvas: Some("#zrpg".into()),
            fit_canvas_to_parent: true,
            ..default()
        }
    }
    #[cfg(target_os = "android")]
    {
        Window {
            mode: bevy::window::WindowMode::BorderlessFullscreen(
                bevy::window::MonitorSelection::Primary,
            ),
            ..default()
        }
    }
    #[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
    {
        Window::default()
    }
}

/// The window's size: the first canvas (320 x 240) at 3x, or on desktop
/// `ZRPG_WINDOW=WxH` (window pixels), for looking at other shapes.
pub fn window_resolution() -> WindowResolution {
    let (w, h) = (crate::screen::WIDTH * 3, crate::screen::HEIGHT * 3);
    #[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
    if let Some((w, h)) = std::env::var("ZRPG_WINDOW").ok().and_then(|v| {
        let (w, h) = v.split_once('x')?;
        Some((w.trim().parse().ok()?, h.trim().parse().ok()?))
    }) {
        return WindowResolution::new(w, h);
    }
    WindowResolution::new(w, h)
}

/// A seed chosen by the player: `--seed N` or `ZRPG_SEED` on desktop,
/// `?seed=N` in the page URL on the web.
pub fn seed_override() -> Option<u64> {
    #[cfg(target_arch = "wasm32")]
    {
        let search = web_sys::window()?.location().search().ok()?;
        search
            .trim_start_matches('?')
            .split('&')
            .find_map(|kv| kv.strip_prefix("seed="))
            .and_then(|s| s.parse().ok())
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let mut args = std::env::args().skip_while(|a| a != "--seed").skip(1);
        args.next()
            .or_else(|| std::env::var("ZRPG_SEED").ok())
            .and_then(|s| s.parse().ok())
    }
}

/// Start in auto mode: `--auto` or `ZRPG_AUTO=1` on desktop, `?auto` in the
/// page URL on the web.
pub fn auto_requested() -> bool {
    #[cfg(target_arch = "wasm32")]
    {
        web_sys::window()
            .and_then(|w| w.location().search().ok())
            .is_some_and(|q| {
                q.trim_start_matches('?')
                    .split('&')
                    .any(|kv| kv == "auto" || kv.starts_with("auto="))
            })
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        std::env::args().any(|a| a == "--auto")
            || std::env::var("ZRPG_AUTO").is_ok_and(|v| v != "0")
    }
}

/// Keep going when the window loses focus or goes out of sight, for
/// captures and checks that a window manager or a headless browser may
/// never focus: `ZRPG_AWAKE=1` on desktop, `?awake` in the page URL on the
/// web. (Tools and scripted runs always do.)
pub fn stay_awake_requested() -> bool {
    #[cfg(target_arch = "wasm32")]
    {
        web_sys::window()
            .and_then(|w| w.location().search().ok())
            .is_some_and(|q| {
                q.trim_start_matches('?')
                    .split('&')
                    .any(|kv| kv == "awake" || kv.starts_with("awake="))
            })
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        std::env::var("ZRPG_AWAKE").is_ok_and(|v| v != "0")
    }
}

/// A different number every run. (`std::time::SystemTime` panics in the
/// browser, so the web asks JavaScript for the time instead.)
pub fn clock_seed() -> u64 {
    #[cfg(target_arch = "wasm32")]
    {
        let ms = js_sys::Date::now();
        let jitter = js_sys::Math::random();
        zrpg_core::rng::mix64(ms.to_bits() ^ jitter.to_bits())
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0)
    }
}

/// Whether to draw as a browser does, for measuring (`ZRPG_WEBLIKE=1`):
/// on one thread, each pipeline made on the frame that first wants it.
/// Always so on the web.
pub fn web_like() -> bool {
    #[cfg(target_arch = "wasm32")]
    {
        true
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        std::env::var("ZRPG_WEBLIKE").is_ok_and(|v| v != "0")
    }
}
