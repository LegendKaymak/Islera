//! Motion that the island and the dock share: digits that roll, signs that
//! give way to each other, and a weather that lives for a moment.

use std::f32::consts::TAU;
use std::hash::Hash;

use hdx_animation::{Eases, key};
use hdx_core::{RectF, Rgba};
use hdx_renderer::path::Seg;
use hdx_renderer::{Icon, Path, Scene, TextStyle};

/// How long the weather's sign lives once it is looked at.
pub(crate) const LIFE_MS: u64 = 4200;

pub(crate) fn lerp(a: f32, b: f32, k: f32) -> f32 {
    a + (b - a) * k
}

/// 0 to 1, slow at both ends.
pub(crate) fn smooth(k: f32) -> f32 {
    let k = k.clamp(0.0, 1.0);
    k * k * (3.0 - 2.0 * k)
}

/// The room a rolling character takes, in sizes.
fn rolled(c: char) -> f32 {
    match c {
        '0'..='9' => 0.6,
        ':' | ' ' | '.' | ',' => 0.3,
        '%' => 0.98,
        '°' => 0.42,
        _ => 0.74,
    }
}

pub(crate) fn rolled_width(s: &str, size: f32) -> f32 {
    s.chars().map(rolled).sum::<f32>() * size
}

/// Digits that roll from one to the next, each in a place of its own.
pub(crate) fn roll(ease: &Eases, name: &str, text: &str, r: RectF, style: TextStyle, color: Rgba, s: &mut Scene) {
    let mut x = r.x;
    let n = text.chars().count();
    for (i, c) in text.chars().enumerate() {
        let w = style.size * rolled(c);
        // Counted from the end: 10:00 gives way to 9:59.
        let place = RectF::new(x - style.size * 0.1, r.y, w + style.size * 0.2, r.h);
        x += w;
        let now = c.to_string();
        let Some((old, k)) = ease.word(key(("roll", name, n - i)), &now) else {
            s.text(now, place, style.center(), color);
            continue;
        };
        let far = style.size * 0.5;
        for (c, dy, part) in [(old, -far * k, 1.0 - k * 1.5), (now, far * (1.0 - k), k * 1.5 - 0.5)] {
            if part > 0.01 {
                s.text(c, place.offset(0.0, dy), style.center(), color.fade(part.min(1.0)));
            }
        }
    }
}

/// The same in the middle of `r`, smaller where it is too long for it.
pub(crate) fn roll_centered(ease: &Eases, name: &str, text: &str, r: RectF, mut style: TextStyle, color: Rgba, s: &mut Scene) {
    let wide = rolled_width(text, 1.0).max(0.1);
    style.size = style.size.min(r.w / wide);
    let w = wide * style.size;
    roll(ease, name, text, RectF { x: r.cx() - w / 2.0, w, ..r }, style, color, s);
}

/// The same, ending where `r` ends.
pub(crate) fn roll_right(ease: &Eases, name: &str, text: &str, r: RectF, style: TextStyle, color: Rgba, s: &mut Scene) {
    let w = rolled_width(text, style.size);
    roll(ease, name, text, RectF { x: r.right() - w, w, ..r }, style, color, s);
}

/// A sign that changes: the old one shrinks away, a pen draws the new one.
pub(crate) fn sign(ease: &Eases, name: impl Hash, icon: Icon, r: RectF, size: f32, color: Rgba, s: &mut Scene) {
    let Some((old, k)) = ease.turn(key(("sign", name)), icon as u64) else { return s.icon(icon, r, size, color) };
    if let Some(old) = Icon::ALL.get(old as usize).filter(|_| k < 0.4) {
        s.icon(*old, r, size * (1.0 - k), color.fade(1.0 - k / 0.4));
    }
    s.icon_drawn(icon, r, size, color, smooth((k - 0.15) / 0.85));
}

/// A sign that answers the pointer, which is there from `heat` 0 to 1: gears
/// and crosses turn, arrows lean to where they lead, a bin shakes.
pub fn eager(icon: Icon, r: RectF, size: f32, color: Rgba, heat: f32, s: &mut Scene) {
    let lean = size * 0.12 * heat;
    // There and back while it comes, still at both ends.
    let shake = |far: f32| far * (heat * TAU * 1.5).sin() * (1.0 - heat);
    let (turns, dx, dy) = match icon {
        Icon::Settings => (heat / 8.0, 0.0, 0.0),
        Icon::Plus | Icon::Close => (heat / 4.0, 0.0, 0.0),
        Icon::Reset => (heat / -6.0, 0.0, 0.0),
        Icon::Trash | Icon::Bell | Icon::Lock => (shake(0.045), 0.0, 0.0),
        Icon::Left | Icon::Previous => (0.0, -lean, 0.0),
        Icon::Right | Icon::Next | Icon::Exit => (0.0, lean, 0.0),
        Icon::Up => (0.0, 0.0, -lean),
        Icon::Down | Icon::Line => (0.0, 0.0, lean),
        Icon::Out => (0.0, lean * 0.7, -lean * 0.7),
        Icon::Pin => (0.03 * heat, 0.0, 0.0),
        _ => (0.0, 0.0, 0.0),
    };
    s.icon_turned(icon, r.offset(dx, dy), size, color, turns);
}

/// The weather's sign, alive until `life` is 1: the sun's rays go round, the
/// moon rocks, clouds drift, rain and snow fall, a bolt strikes. It ends as
/// the still picture.
pub(crate) fn sky(icon: Icon, r: RectF, size: f32, color: Rgba, life: f32, s: &mut Scene) {
    if life >= 1.0 {
        return s.icon(icon, r, size, color);
    }
    let left = 1.0 - life.max(0.0);
    // Lively at first, slower towards the end.
    let gone = 1.0 - left * left;
    let sway = |turns: f32| left * (life * TAU * turns).sin();
    match icon {
        Icon::Sun => s.icon_turned(icon, r, size, color, 0.5 * (gone - 1.0)),
        Icon::Moon => s.icon_turned(icon, r, size, color, 0.04 * sway(3.0)),
        Icon::Cloud | Icon::Fog => s.icon(icon, r.offset(size * 0.1 * sway(2.0), 0.0), size, color),
        Icon::Rain | Icon::Snow | Icon::Storm => {
            let at = r.centered(size, size);
            let k = size / 24.0;
            let all = &icon.path().0;
            let cloud = all.iter().position(|s| *s == Seg::Close).map_or(all.len(), |i| i + 1);
            let mut line = |part: &[Seg], dx: f32, dy: f32, seen: f32| {
                s.path(Path(part.to_vec()).placed(k, at.x + dx * k, at.y + dy * k), Scene::pen(size), color.fade(seen));
            };
            line(&all[..cloud], 0.0, 0.0, 1.0);
            for (i, drop) in all[cloud..].chunk_by(|_, b| !matches!(b, Seg::Move(_))).enumerate() {
                if icon == Icon::Storm {
                    line(drop, 0.0, 0.0, 1.0 - left.sqrt() * (0.5 - 0.5 * (life * TAU * 5.0).cos()));
                    continue;
                }
                // Out of sight halfway, then anew out of the cloud; each a
                // third behind the one before, and all in place at the end.
                let f = (gone * 5.0 + i as f32 / 3.0 * left).fract();
                let fall = f - f32::from(f >= 0.5);
                let dx = if icon == Icon::Snow { (f * TAU).sin() * 1.1 } else { -fall * 2.4 };
                line(drop, dx, fall * 7.0, (1.0 - 2.0 * fall.abs()).max(0.0));
            }
        }
        _ => s.icon(icon, r, size, color),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hdx_renderer::Cmd;

    const R: RectF = RectF::new(10.0, 10.0, 24.0, 24.0);

    #[test]
    fn the_weather_comes_to_rest_as_its_still_picture() {
        for icon in [Icon::Sun, Icon::Moon, Icon::Cloud, Icon::Rain, Icon::Snow, Icon::Storm, Icon::Fog] {
            let shown = |life: f32| {
                let mut s = Scene::default();
                sky(icon, R, 24.0, Rgba::WHITE, life, &mut s);
                s
            };
            assert_ne!(shown(0.3), shown(0.34), "{icon:?} moves");
            // A moment before the end nothing jumps any more.
            let points = |s: &Scene| -> Vec<(f32, f32)> {
                let of = |p: &Path| p.0.iter().filter_map(|s| if let Seg::Move(p) | Seg::Line(p) | Seg::Cubic(_, _, p) = s { Some(*p) } else { None }).collect::<Vec<_>>();
                s.cmds.iter().flat_map(|c| if let Cmd::StrokePath { path, .. } = c { of(path) } else { vec![] }).collect()
            };
            let (a, b) = (points(&shown(0.999)), points(&shown(1.0)));
            assert_eq!(a.len(), b.len(), "{icon:?}");
            if icon != Icon::Sun {
                assert!(a.iter().zip(&b).all(|(a, b)| (a.0 - b.0).hypot(a.1 - b.1) < 0.3), "{icon:?}");
            }
        }
    }

    #[test]
    fn a_sign_changes_and_then_stands() {
        let mut e = Eases::default();
        let feel = hdx_animation::Feel::new(1.0, 0.0);
        e.step(0.0, feel, true);
        let mut shown = |icon| {
            let mut s = Scene::default();
            sign(&e, "x", icon, R, 20.0, Rgba::WHITE, &mut s);
            let moves = e.step(0.02, feel, true);
            (s, moves)
        };
        assert_eq!(shown(Icon::Wifi).0.cmds.len(), 1);
        shown(Icon::Offline);
        assert!(shown(Icon::Offline).1);
        let mut n = 0;
        while shown(Icon::Offline).1 {
            n += 1;
            assert!(n < 200);
        }
        let mut still = Scene::default();
        still.icon(Icon::Offline, R, 20.0, Rgba::WHITE);
        assert_eq!(shown(Icon::Offline).0, still);
    }
}
