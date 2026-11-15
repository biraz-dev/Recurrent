//! Low-resolution rendering: the 3D view and the HUD draw into a small
//! image, the canvas, which a 2D camera scales up to the window by whole
//! pixels.
//!
//! The canvas follows the window. Its scale is the whole number of window
//! pixels per canvas pixel that brings it nearest 240 rows, so the art keeps
//! its size on any screen, and its width fills the window, so a wide window
//! shows more of the world to the sides instead of black bars. A 960 x 720
//! window is exactly 320 x 240 at 3x, as the game was first drawn. Windows
//! narrower than 4:3 (a phone held upright) keep 320 x 240 with bars above
//! and below, and the canvas is never wider than 2.4 times its height, so an
//! ultrawide window gets bars at the sides. Its width and height are even
//! (cropping a pixel more at most), so the view's centre lines fall between
//! pixels, as at 320 x 240: an odd count puts a pixel's centre on the line,
//! and wherever the world has a seam down a corridor's middle (the ruins'
//! sky does) that pixel shows it, a bright line from the vanishing point.

use bevy::camera::RenderTarget;
use bevy::core_pipeline::tonemapping::Tonemapping;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureFormat};
use bevy::window::PrimaryWindow;

/// The canvas the art was made for: the narrowest there is, and the
/// height every other canvas keeps near.
pub const WIDTH: u32 = 320;
pub const HEIGHT: u32 = 240;
/// The widest canvas, as a fraction of its height (2.4).
const MAX_ASPECT: (u32, u32) = (12, 5);
/// Where the ground band starts, as a share of the canvas's height (row 200
/// of 240): creatures' feet land below it, so the HUD keeps out.
const GROUND_BAND: (u32, u32) = (5, 6);

/// The canvas's size in pixels, and how many window pixels each one takes.
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct Canvas {
    pub width: u32,
    pub height: u32,
    /// Window (physical) pixels per canvas pixel: whole, unless the window
    /// is smaller than 320 x 240.
    pub scale: f32,
}

impl Default for Canvas {
    fn default() -> Self {
        Canvas {
            width: WIDTH,
            height: HEIGHT,
            scale: 1.0,
        }
    }
}

impl Canvas {
    /// The canvas for a window of `w` x `h` physical pixels.
    pub fn for_window(w: u32, h: u32) -> Canvas {
        // As before: 320 x 240, as large as fits by whole pixels, with bars.
        let letterbox = || {
            let fit = (w as f32 / WIDTH as f32).min(h as f32 / HEIGHT as f32);
            // Whole-pixel scaling keeps pixels crisp; fall back to
            // fractional below 1x.
            let scale = if fit >= 1.0 { fit.floor() } else { fit };
            Canvas {
                width: WIDTH,
                height: HEIGHT,
                scale: scale.max(0.01),
            }
        };
        // Landscape only: narrower than 4:3 keeps the old canvas.
        if w == 0 || h == 0 || w * 3 < h * 4 {
            return letterbox();
        }
        let rows = |s: u32| h.div_ceil(s).next_multiple_of(2);
        let cols = |s: u32| w.div_ceil(s).next_multiple_of(2);
        // The whole scales either side of 240 rows; the one nearer wins (on
        // a tie, the one with more rows). Never narrower than 320.
        let best = [(h / HEIGHT).max(1), h.div_ceil(HEIGHT).max(1)]
            .into_iter()
            .filter(|&s| cols(s) >= WIDTH)
            .min_by_key(|&s| (rows(s).abs_diff(HEIGHT), s));
        let Some(s) = best else {
            return letterbox();
        };
        let height = rows(s);
        Canvas {
            width: cols(s).min(height * MAX_ASPECT.0 / MAX_ASPECT.1 / 2 * 2),
            height,
            scale: s as f32,
        }
    }

    /// Canvas columns either side of the central 320.
    pub fn margin(&self) -> f32 {
        self.width.saturating_sub(WIDTH) as f32 / 2.0
    }

    /// The first row of the ground band, where creatures' feet land.
    pub fn ground_band(&self) -> f32 {
        (self.height * GROUND_BAND.0 / GROUND_BAND.1) as f32
    }

    fn size(&self) -> Vec2 {
        Vec2::new(self.width as f32, self.height as f32)
    }
}

/// Every canvas a window can get, from the letterboxed 320 x 240 to the
/// widest: every window height from 240 to 1600 rows (taller ones only
/// repeat these, their rows near 240 again), at every width from 4:3 to
/// past the widest a canvas takes.
#[cfg(test)]
pub(crate) fn every_canvas() -> Vec<Canvas> {
    let mut seen = std::collections::BTreeMap::new();
    let mut add = |c: Canvas| {
        seen.entry((c.width, c.height)).or_insert(c);
    };
    add(Canvas::for_window(1080, 2400));
    for h in HEIGHT..=1600 {
        for w in h * 4 / 3..=h * 3 {
            add(Canvas::for_window(w, h));
        }
    }
    seen.into_values().collect()
}

/// The offscreen image the game world renders into.
#[derive(Resource)]
pub struct LowResTarget(pub Handle<Image>);

#[derive(Component)]
struct Upscaled;

pub struct ScreenPlugin;

impl Plugin for ScreenPlugin {
    fn build(&self, app: &mut App) {
        let mut images = app.world_mut().resource_mut::<Assets<Image>>();
        let image = Image::new_target_texture(WIDTH, HEIGHT, TextureFormat::Rgba8UnormSrgb, None);
        let handle = images.add(image);
        app.insert_resource(LowResTarget(handle))
            .init_resource::<Canvas>()
            .add_systems(Startup, spawn_presenter)
            .add_systems(PreUpdate, follow_window)
            .add_systems(PostUpdate, fit_to_window);
        #[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
        app.add_systems(Update, toggle_fullscreen);
    }
}

fn spawn_presenter(mut commands: Commands, target: Res<LowResTarget>) {
    commands.spawn((
        Camera2d,
        Camera {
            order: 1,
            ..default()
        },
        Tonemapping::None,
        Msaa::Off,
    ));
    commands.spawn((Sprite::from_image(target.0.clone()), Upscaled));
}

/// Render-target settings for the world camera.
pub fn world_target(target: &LowResTarget) -> RenderTarget {
    target.0.clone().into()
}

/// Size the canvas for the window, resizing the world's image when its
/// pixel count changes (the cameras and the HUD follow it).
fn follow_window(
    windows: Query<&Window, With<PrimaryWindow>>,
    target: Res<LowResTarget>,
    mut canvas: ResMut<Canvas>,
    mut images: ResMut<Assets<Image>>,
) {
    let Ok(window) = windows.single() else {
        return;
    };
    let next = Canvas::for_window(window.physical_width(), window.physical_height());
    if *canvas == next {
        return;
    }
    if (canvas.width, canvas.height) != (next.width, next.height)
        && let Some(mut image) = images.get_mut(&target.0)
    {
        image.resize(Extent3d {
            width: next.width,
            height: next.height,
            depth_or_array_layers: 1,
        });
    }
    info!(
        "canvas {}x{} at {}x for a {}x{} window",
        next.width,
        next.height,
        next.scale,
        window.physical_width(),
        window.physical_height()
    );
    *canvas = next;
}

/// Lay the canvas over the window: centred, scaled, and with its corner on
/// a whole window pixel, so every canvas pixel covers the same number of
/// window pixels.
fn fit_to_window(
    windows: Query<&Window, With<PrimaryWindow>>,
    canvas: Res<Canvas>,
    mut sprites: Query<(&mut Transform, &mut Sprite), With<Upscaled>>,
) {
    let Ok(window) = windows.single() else {
        return;
    };
    let ui = window.scale_factor();
    let screen = Vec2::new(
        window.physical_width() as f32,
        window.physical_height() as f32,
    );
    let image = canvas.size() * canvas.scale;
    let corner = ((screen - image) / 2.0).floor();
    // From the window's centre to the image's, in logical units (y up).
    let centre = (corner + image / 2.0 - screen / 2.0) / ui;
    let translation = Vec3::new(centre.x, -centre.y, 0.0);
    let scale = Vec3::new(canvas.scale / ui, canvas.scale / ui, 1.0);
    for (mut t, mut sprite) in &mut sprites {
        if t.translation != translation || t.scale != scale {
            t.translation = translation;
            t.scale = scale;
        }
        if sprite.custom_size != Some(canvas.size()) {
            sprite.custom_size = Some(canvas.size());
        }
    }
}

/// F11 switches between a window and the whole screen (borderless).
#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
fn toggle_fullscreen(
    keys: Res<ButtonInput<KeyCode>>,
    mut windows: Query<&mut Window, With<PrimaryWindow>>,
) {
    use bevy::window::{MonitorSelection, WindowMode};
    if !keys.just_pressed(KeyCode::F11) {
        return;
    }
    for mut window in &mut windows {
        window.mode = match window.mode {
            WindowMode::Windowed => WindowMode::BorderlessFullscreen(MonitorSelection::Current),
            _ => WindowMode::Windowed,
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn canvas(w: u32, h: u32) -> (u32, u32, f32) {
        let c = Canvas::for_window(w, h);
        (c.width, c.height, c.scale)
    }

    #[test]
    fn the_first_window_is_the_first_canvas() {
        assert_eq!(canvas(960, 720), (320, 240, 3.0));
    }

    #[test]
    fn wide_windows_fill_with_rows_near_240() {
        assert_eq!(canvas(1920, 1080), (384, 216, 5.0));
        assert_eq!(canvas(2560, 1440), (428, 240, 6.0));
        assert_eq!(canvas(1366, 768), (456, 256, 3.0));
        assert_eq!(canvas(1280, 720), (428, 240, 3.0));
        // A phone held sideways, 20:9.
        assert_eq!(canvas(2400, 1080), (480, 216, 5.0));
    }

    #[test]
    fn the_canvas_covers_the_window_cropping_under_two_pixels() {
        for (w, h) in [
            (1920, 1080),
            (2560, 1440),
            (1366, 768),
            (1367, 769),
            (2400, 1080),
            (1280, 720),
            (1600, 900),
        ] {
            let c = Canvas::for_window(w, h);
            let s = c.scale as u32;
            assert!(
                c.width * s >= w && c.width * s - w < 2 * s,
                "{w}x{h}: {c:?}"
            );
            assert!(
                c.height * s >= h && c.height * s - h < 2 * s,
                "{w}x{h}: {c:?}"
            );
        }
    }

    #[test]
    fn the_canvas_has_even_sides() {
        // So the view's centre lines fall between pixels: at 1280 x 720 an
        // odd 427 columns showed the ruins' sky through a seam down the
        // middle of the view.
        for h in (200..2200).step_by(13) {
            for aspect in [1.0, 1.25, 4.0 / 3.0, 1.6, 16.0 / 9.0, 2.0, 2.22, 2.4, 3.5] {
                let w = (h as f32 * aspect) as u32;
                let c = Canvas::for_window(w, h);
                assert!(
                    c.width.is_multiple_of(2) && c.height.is_multiple_of(2),
                    "{w}x{h}: {c:?}"
                );
            }
        }
    }

    #[test]
    fn a_portrait_phone_letterboxes() {
        // 1080 x 2400 upright: the old 320 x 240, three window pixels each,
        // with bars above and below.
        assert_eq!(canvas(1080, 2400), (320, 240, 3.0));
        // Just narrower than 4:3 too.
        assert_eq!(canvas(1279, 960), (320, 240, 3.0));
    }

    #[test]
    fn an_ultrawide_is_capped_and_pillarboxed() {
        let c = Canvas::for_window(5120, 1440);
        assert_eq!((c.width, c.height, c.scale), (576, 240, 6.0));
        assert!((c.width as f32 * c.scale) < 5120.0);
        let c = Canvas::for_window(3840, 1080);
        assert_eq!((c.width, c.height), (518, 216));
        // 21:9 still fills.
        assert_eq!(canvas(3440, 1440), (574, 240, 6.0));
    }

    #[test]
    fn never_narrower_than_the_art() {
        // 4:3 at 1080 rows would be 288 x 216: take the finer scale instead.
        assert_eq!(canvas(1440, 1080), (360, 270, 4.0));
        // Too small for 320 columns at 1x: the old fallback.
        assert_eq!(canvas(300, 225), (320, 240, 300.0 / 320.0));
        for h in (240..2200).step_by(7) {
            let w = h * 4 / 3 + 1;
            let c = Canvas::for_window(w, h);
            assert!(c.width >= WIDTH, "{w}x{h}: {c:?}");
        }
    }

    #[test]
    fn every_canvas_is_every_one_there_is() {
        let all = every_canvas();
        let has = |w, h| all.iter().any(|c| (c.width, c.height) == (w, h));
        // The ones the other tests name, and the extremes.
        for (w, h) in [
            (320, 240),
            (384, 216),
            (428, 240),
            (456, 256),
            (480, 216),
            (576, 240),
        ] {
            assert!(has(w, h), "{w}x{h}");
        }
        assert!(all.len() > 1000, "{}", all.len());
        assert_eq!(all.iter().map(|c| c.width).max(), Some(768));
        // Taller windows only give canvases already there.
        for (w, h) in [(3840, 2160), (5120, 2160), (2560, 1600), (7680, 4320)] {
            let c = Canvas::for_window(w, h);
            assert!(has(c.width, c.height), "{w}x{h}: {c:?}");
        }
    }

    #[test]
    fn the_ground_band_scales_with_the_rows() {
        assert_eq!(Canvas::default().ground_band(), 200.0);
        assert_eq!(Canvas::for_window(1920, 1080).ground_band(), 180.0);
    }
}
