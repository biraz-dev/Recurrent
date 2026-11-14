//! Notices: one short line of small text, centred low on the screen. A
//! passing notice says something for a moment and fades quickly (a restart
//! to confirm, a potion kept at full health, a refused shot or spell); a
//! standing one stays while its reason lasts (the pause) and shows whenever
//! no passing one does. Any system can post one with [`Notice::show`].
//!
//! The line has its own layer over the view, apart from the HUD.

use bevy::prelude::*;
use zrpg_core::{Event, Refusal};

use crate::view::PlayerCamera;
use crate::{Frame, GameEvent, Run};

/// A passing notice fades out over its last this many seconds.
const FADE_SECS: f32 = 0.25;
/// How long the game's own refusals stay up.
const REFUSAL_SECS: f32 = 1.4;
const FONT_PX: f32 = 8.0;
/// Above the HUD's bars, below the middle of the view.
const BOTTOM_PX: f32 = 70.0;
const INK: Color = Color::srgb(0.9, 0.86, 0.78);

pub struct NoticePlugin;

impl Plugin for NoticePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Notice>()
            .add_systems(PostStartup, spawn)
            .add_systems(
                Update,
                (react_to_events, show).chain().in_set(Frame::Present),
            );
    }
}

/// The line to show.
#[derive(Resource, Default, Debug)]
pub struct Notice {
    /// The passing notice, and its seconds left.
    text: String,
    left: f32,
    /// The standing notice, if any.
    standing: Option<String>,
}

impl Notice {
    /// Show `text` for `seconds` (fading out at the end), in place of
    /// whatever passing notice was up.
    pub fn show(&mut self, text: impl Into<String>, seconds: f32) {
        self.text = text.into();
        self.left = seconds.max(0.0);
    }

    /// Put up (or with `None` take down) the standing notice. Cheap to call
    /// every frame.
    pub fn stand(&mut self, text: Option<&str>) {
        if self.standing.as_deref() != text {
            self.standing = text.map(str::to_owned);
        }
    }

    /// Take the passing notice down at once.
    pub fn clear(&mut self) {
        self.left = 0.0;
    }

    /// Let `dt` seconds pass.
    fn tick(&mut self, dt: f32) {
        self.left = (self.left - dt).max(0.0);
    }

    /// What to show now, and how opaque (0 to 1).
    pub fn line(&self) -> Option<(&str, f32)> {
        if self.left > 0.0 {
            Some((&self.text, (self.left / FADE_SECS).min(1.0)))
        } else {
            self.standing.as_deref().map(|s| (s, 1.0))
        }
    }
}

#[derive(Component)]
struct NoticeLine;

fn spawn(mut commands: Commands, cams: Query<Entity, With<PlayerCamera>>) {
    let Ok(cam) = cams.single() else {
        return;
    };
    commands
        .spawn((
            UiTargetCamera(cam),
            // Over every screen: a notice can concern any of them.
            GlobalZIndex(12),
            Node {
                position_type: PositionType::Absolute,
                width: percent(100),
                bottom: px(BOTTOM_PX),
                justify_content: JustifyContent::Center,
                ..default()
            },
        ))
        .with_children(|row| {
            row.spawn((
                NoticeLine,
                Text::new(""),
                TextFont {
                    font_size: FontSize::Px(FONT_PX),
                    ..default()
                },
                TextLayout::justify(Justify::Center),
                TextColor(INK),
                TextShadow {
                    offset: Vec2::new(1.0, 1.0),
                    color: Color::srgba(0.0, 0.0, 0.0, 0.85),
                },
                Visibility::Hidden,
            ));
        });
}

/// The game's own refusals, said in words: a kept potion, an empty quiver,
/// a spell with nothing to strike, loot left lying for want of room.
fn react_to_events(
    run: Res<Run>,
    mut events: MessageReader<GameEvent>,
    mut notice: ResMut<Notice>,
) {
    for GameEvent(event) in events.read() {
        let text = match *event {
            Event::ItemRefused {
                reason: Refusal::FullHealth,
                ..
            } => "Already at full health",
            Event::OutOfArrows => "No arrows left",
            Event::SpellFizzled { .. } => "Nothing to strike",
            Event::Moved { to, .. } => match left_lying(&run, to) {
                Some(text) => text,
                None => continue,
            },
            _ => continue,
        };
        notice.show(text, REFUSAL_SECS);
    }
}

/// Why loot still lies where the player stands, if it does: walking onto
/// it takes all there is room for (gold always), so the bag or the quiver
/// is full.
fn left_lying(run: &Run, at: zrpg_core::GridPos) -> Option<&'static str> {
    let drop = run.drops.iter().find(|d| d.pos == at)?;
    if drop.items.items().next().is_some() {
        Some("Your bag is full")
    } else {
        (drop.arrows > 0).then_some("Your quiver is full")
    }
}

fn show(
    time: Res<Time>,
    mut notice: ResMut<Notice>,
    mut lines: Query<(&mut Text, &mut TextColor, &mut Visibility), With<NoticeLine>>,
) {
    notice.tick(time.delta_secs());
    for (mut text, mut color, mut vis) in &mut lines {
        let Some((line, alpha)) = notice.line() else {
            if *vis != Visibility::Hidden {
                *vis = Visibility::Hidden;
            }
            continue;
        };
        if text.0 != line {
            text.0 = line.to_owned();
        }
        color.0 = INK.with_alpha(alpha);
        if *vis != Visibility::Inherited {
            *vis = Visibility::Inherited;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_passing_notice_fades_then_the_standing_one_returns() {
        let mut n = Notice::default();
        assert_eq!(n.line(), None);
        n.stand(Some("PAUSED"));
        assert_eq!(n.line(), Some(("PAUSED", 1.0)));
        n.show("Press R again", 2.0);
        assert_eq!(n.line(), Some(("Press R again", 1.0)));
        n.tick(1.9);
        let (text, alpha) = n.line().unwrap();
        assert_eq!(text, "Press R again");
        assert!(alpha > 0.0 && alpha < 1.0, "fading: {alpha}");
        n.tick(0.2);
        assert_eq!(n.line(), Some(("PAUSED", 1.0)));
        n.stand(None);
        assert_eq!(n.line(), None);
        n.show("gone", 1.0);
        n.clear();
        assert_eq!(n.line(), None);
    }
}
