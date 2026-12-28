//! The themes, and what the user's own choices make of them.

use serde::{Deserialize, Serialize};

use crate::color::{Rgba, readable_on, stands_out};
use crate::config::{AccentSource, Appearance};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ThemeId {
    #[default]
    HyperGlass,
    Aurora,
    Midnight,
    Frost,
    Amoled,
    Minimal,
    Classic,
    Light,
    Dark,
    Transparent,
    Ocean,
    Forest,
    Sunset,
    Rose,
    Violet,
    LiquidGlass,
    Custom,
    Expressive,
    ExpressiveLight,
}

impl ThemeId {
    pub const ALL: [ThemeId; 19] = [
        ThemeId::HyperGlass,
        ThemeId::LiquidGlass,
        ThemeId::Expressive,
        ThemeId::ExpressiveLight,
        ThemeId::Ocean,
        ThemeId::Forest,
        ThemeId::Sunset,
        ThemeId::Rose,
        ThemeId::Violet,
        ThemeId::Aurora,
        ThemeId::Midnight,
        ThemeId::Amoled,
        ThemeId::Minimal,
        ThemeId::Dark,
        ThemeId::Transparent,
        ThemeId::Frost,
        ThemeId::Light,
        ThemeId::Classic,
        ThemeId::Custom,
    ];

    /// Its name's key in the language files.
    pub fn key(self) -> &'static str {
        match self {
            ThemeId::HyperGlass => "theme.hyper-glass",
            ThemeId::Aurora => "theme.aurora",
            ThemeId::Midnight => "theme.midnight",
            ThemeId::Frost => "theme.frost",
            ThemeId::Amoled => "theme.amoled",
            ThemeId::Minimal => "theme.minimal",
            ThemeId::Classic => "theme.classic",
            ThemeId::Light => "theme.light",
            ThemeId::Dark => "theme.dark",
            ThemeId::Transparent => "theme.transparent",
            ThemeId::Ocean => "theme.ocean",
            ThemeId::Forest => "theme.forest",
            ThemeId::Sunset => "theme.sunset",
            ThemeId::Rose => "theme.rose",
            ThemeId::Violet => "theme.violet",
            ThemeId::LiquidGlass => "theme.liquid",
            ThemeId::Custom => "theme.custom",
            ThemeId::Expressive => "theme.expressive",
            ThemeId::ExpressiveLight => "theme.expressive-light",
        }
    }
}

/// What lies behind the tint.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Backdrop {
    /// The desktop, blurred by the compositor.
    Blur,
    /// Nothing shows through.
    Solid,
    /// The desktop as it is.
    Clear,
    /// The desktop, bent as by a thick pane of glass.
    Liquid,
}

/// The bed of what can't be taken back, with white words on it.
pub const DANGER: Rgba = Rgba(0xD1, 0x34, 0x3A, 255);

/// A theme ready to draw with.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Theme {
    pub backdrop: Backdrop,
    /// The body's colour; its opacity says how much shows through.
    pub tint: Rgba,
    /// A second colour the tint runs to, bottom right.
    pub wash: Option<Rgba>,
    /// Words and icons.
    pub ink: Rgba,
    /// The two ends of the edge light; the first is the accent.
    pub accent: Rgba,
    pub accent2: Rgba,
    /// Strength of the light on the top edge, 0 to 1.
    pub sheen: f32,
    /// How much less than usual pale words are faded, 0 to 1: they stand on
    /// very clear glass.
    pub firm: f32,
    pub border: f32,
    pub shadow: f32,
    /// Corner radius of an open island, in units.
    pub radius: f32,
    /// How much liquid glass diffuses what is behind it, in units.
    pub soft: f32,
    /// Material 3 Expressive: shapes that change, springy lines, tonal colour.
    pub expressive: bool,
    /// A calmer, deeper version of the accent for what is chosen, and the
    /// words on it.
    pub container: Rgba,
    pub on_container: Rgba,
}

impl Theme {
    /// `k` of the way to `to`, for the moment in which one gives way to the
    /// other. How the desktop shows through changes at once.
    pub fn toward(&self, to: &Theme, k: f32) -> Theme {
        let n = |a: f32, b: f32| a + (b - a) * k;
        let wash = (self.wash.is_some() || to.wash.is_some()).then(|| self.wash.unwrap_or(self.tint).mix(to.wash.unwrap_or(to.tint), k));
        // Once a lens is removed, even the first transition frame must cover the desktop.
        let density = |c: Rgba| if to.backdrop == Backdrop::Solid { c.alpha(1.0) } else { c };
        Theme {
            tint: density(self.tint.mix(to.tint, k)),
            wash: wash.map(density),
            ink: self.ink.mix(to.ink, k),
            accent: self.accent.mix(to.accent, k),
            accent2: self.accent2.mix(to.accent2, k),
            border: n(self.border, to.border),
            shadow: n(self.shadow, to.shadow),
            sheen: n(self.sheen, to.sheen),
            firm: n(self.firm, to.firm),
            soft: n(self.soft, to.soft),
            container: self.container.mix(to.container, k),
            on_container: self.on_container.mix(to.on_container, k),
            ..*to
        }
    }

    /// Secondary words.
    pub fn dim(&self) -> Rgba {
        self.pale(if self.is_light() { 0.68 } else { 0.72 })
    }
    /// Separators and hints.
    pub fn faint(&self) -> Rgba {
        // Dark words lose more by fading than light ones do.
        self.pale(if self.is_light() { 0.56 } else { 0.48 })
    }
    /// The ink so much faded, and less on glass that is very clear.
    fn pale(&self, k: f32) -> Rgba {
        self.ink.fade(k + (1.0 - k) * self.firm)
    }
    /// What the words really stand on where the desktop behind is as unlucky
    /// as it can be: white under a dark glass, black under a light one.
    pub fn ground(&self) -> Rgba {
        let under = if self.is_light() { Rgba::BLACK } else { Rgba::WHITE };
        under.mix(self.tint.alpha(1.0), f32::from(self.tint.3) / 255.0)
    }
    /// What runs out, or could be lost: red, as red as can be read here.
    pub fn warn(&self) -> Rgba {
        let red = readable_on(Rgba::rgb(0xF0453F), self.tint.alpha(1.0));
        // Liquid glass has turned to what is behind it already.
        if self.backdrop == Backdrop::Liquid { red } else { stands_out(red, self.ground(), 3.0) }
    }
    /// The surface of cards and buttons.
    pub fn card(&self) -> Rgba {
        if self.backdrop == Backdrop::Liquid { self.bed(0.24) } else { self.ink.fade(0.075) }
    }
    /// What words lie on where clear glass shows everything: its own colour,
    /// a little of it, so that a bright spot behind doesn't drown them.
    pub fn bed(&self, k: f32) -> Rgba {
        self.tint.alpha(1.0).mix(self.ink, 0.1).alpha(k)
    }
    pub fn card_hover(&self) -> Rgba {
        if self.backdrop == Backdrop::Liquid { self.tint.alpha(1.0).mix(self.ink, 0.3).alpha(0.34) } else { self.ink.fade(0.14) }
    }
    pub fn is_light(&self) -> bool {
        self.ink.luminance() < 0.4
    }
    /// Words on top of the accent.
    pub fn on_accent(&self) -> Rgba {
        let (dark, light) = (Rgba::rgb(0x0B0E11), Rgba::WHITE);
        if self.accent.contrast(dark) >= self.accent.contrast(light) { dark } else { light }
    }
}

fn built_in(id: ThemeId, custom: &crate::config::CustomTheme) -> Theme {
    let base = Theme {
        backdrop: Backdrop::Blur,
        // This glass (colour, density, accent, corners) and the five coloured
        // ones below are PixelPerch's (MIT); see COMPONENT_MAP.md.
        // Denser than there: white words have to be read over a white page too.
        tint: Rgba(0x1C, 0x1C, 0x1E, 0xA4),
        wash: None,
        ink: Rgba::WHITE,
        accent: Rgba::rgb(0x2BE4EA),
        accent2: Rgba::rgb(0x2BE4EA),
        sheen: 0.0,
        firm: 0.0,
        border: 0.0,
        shadow: 0.4,
        radius: 28.0,
        soft: 0.0,
        expressive: false,
        container: Rgba::rgb(0x2BE4EA).alpha(0.22),
        on_container: Rgba::WHITE,
    };
    let glass = |tint, accent| Theme { tint: Rgba::rgb(tint).alpha(0.78), accent: Rgba::rgb(accent), accent2: Rgba::rgb(accent), ..base };
    match id {
        ThemeId::HyperGlass => base,
        // White switches with dark signs, as in Apple's Control Center.
        ThemeId::LiquidGlass => Theme {
            backdrop: Backdrop::Liquid,
            tint: Rgba::rgb(0x0B0D12).alpha(0.18),
            accent: Rgba::rgb(0xF5F7FA),
            accent2: Rgba::rgb(0xF5F7FA),
            shadow: 0.36,
            radius: 36.0,
            soft: 9.0,
            ..base
        },
        ThemeId::Ocean => glass(0x0B253B, 0x66CCFF),
        ThemeId::Forest => glass(0x0F291C, 0x83E3A2),
        ThemeId::Sunset => glass(0x351814, 0xFFA56E),
        ThemeId::Rose => glass(0x341328, 0xFF98C8),
        ThemeId::Violet => glass(0x22183A, 0xBEA6FF),
        ThemeId::Aurora => {
            Theme { tint: Rgba::rgb(0x0A2A2A).alpha(0.78), wash: Some(Rgba::rgb(0x1B2350).alpha(0.82)), accent: Rgba::rgb(0x6BF2C2), accent2: Rgba::rgb(0x8FA6FF), ..base }
        }
        ThemeId::Midnight => Theme {
            backdrop: Backdrop::Solid,
            tint: Rgba::rgb(0x0C1228),
            wash: Some(Rgba::rgb(0x141B3C)),
            ink: Rgba::rgb(0xE9EDFB),
            accent: Rgba::rgb(0xF2CB7A),
            accent2: Rgba::rgb(0x8FA8FF),
            ..base
        },
        ThemeId::Frost => {
            Theme { tint: Rgba::rgb(0xEAF1F6).alpha(0.82), ink: Rgba::rgb(0x14212C), accent: Rgba::rgb(0x0B62A8), accent2: Rgba::rgb(0x0C8C7F), border: 0.0, shadow: 0.32, ..base }
        }
        ThemeId::Amoled => {
            Theme { backdrop: Backdrop::Solid, tint: Rgba::BLACK, ink: Rgba::WHITE, accent: Rgba::rgb(0xFF6B5E), accent2: Rgba::rgb(0xFFC65C), sheen: 0.0, shadow: 0.0, ..base }
        }
        ThemeId::Minimal => Theme {
            backdrop: Backdrop::Solid,
            tint: Rgba::rgb(0x1C1C1D),
            ink: Rgba::rgb(0xECEAE5),
            accent: Rgba::rgb(0xECEAE5),
            accent2: Rgba::rgb(0xECEAE5),
            sheen: 0.0,
            border: 0.0,
            shadow: 0.0,
            radius: 22.0,
            ..base
        },
        ThemeId::Classic => Theme {
            backdrop: Backdrop::Solid,
            tint: Rgba::rgb(0xD9DDE2),
            ink: Rgba::rgb(0x1B2026),
            accent: Rgba::rgb(0x0A55A0),
            accent2: Rgba::rgb(0x0A55A0),
            sheen: 0.9,
            border: 0.3,
            shadow: 0.35,
            radius: 8.0,
            ..base
        },
        ThemeId::Light => Theme {
            backdrop: Backdrop::Solid,
            tint: Rgba::rgb(0xFBFAF7),
            ink: Rgba::rgb(0x1E2022),
            accent: Rgba::rgb(0x2A6E4E),
            accent2: Rgba::rgb(0xB4642A),
            sheen: 0.0,
            border: 0.1,
            shadow: 0.35,
            ..base
        },
        ThemeId::Dark => {
            Theme { backdrop: Backdrop::Solid, tint: Rgba::rgb(0x212326), ink: Rgba::rgb(0xECEEF0), accent: Rgba::rgb(0xF2A65A), accent2: Rgba::rgb(0xE5717F), sheen: 0.25, ..base }
        }
        ThemeId::Transparent => Theme { backdrop: Backdrop::Clear, tint: Rgba::rgb(0x0A0D10).alpha(0.6), ink: Rgba::WHITE, sheen: 0.3, border: 0.2, shadow: 0.0, ..base },
        // Google's baseline seed; the user's accent, when chosen, takes its place.
        ThemeId::Expressive => tonal(Rgba::rgb(0x6750A4), false),
        ThemeId::ExpressiveLight => tonal(Rgba::rgb(0x6750A4), true),
        ThemeId::Custom => {
            let tint = Rgba::from_hsl(custom.tint_hue, custom.tint_saturation, custom.tint_lightness);
            let light = tint.luminance() > 0.3;
            let accent = Rgba::from_hsl(custom.accent_hue, 0.85, if light { 0.36 } else { 0.72 });
            Theme {
                backdrop: if custom.blur { Backdrop::Blur } else { Backdrop::Solid },
                tint: if custom.blur { tint.alpha(0.78) } else { tint },
                ink: if light { Rgba::rgb(0x17191C) } else { Rgba::rgb(0xF4F5F6) },
                accent,
                accent2: Rgba::from_hsl(custom.accent_hue + 70.0, 0.8, if light { 0.36 } else { 0.74 }),
                ..base
            }
        }
    }
}

/// A Material 3 scheme grown from one colour: the surface, the words, the
/// primary and tertiary colours and the primary container all share its
/// hue, at the tones the scheme gives them.
fn tonal(seed: Rgba, light: bool) -> Theme {
    let (h, s, _) = seed.to_hsl();
    // Greys stay grey; any colour is given enough of itself to read as it.
    let c = if s < 0.08 { 0.0 } else { s.max(0.45) };
    // A tone is Material's lightness, 0 black to 100 white, as the eye sees it.
    let at = |hue: f32, sat: f32, tone: f32| {
        let want = ((tone + 16.0) / 116.0).powi(3);
        let (mut lo, mut hi) = (0.0_f32, 1.0_f32);
        for _ in 0..24 {
            let mid = (lo + hi) / 2.0;
            if Rgba::from_hsl(hue, (c * sat).min(1.0), mid).luminance() < want {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        Rgba::from_hsl(hue, (c * sat).min(1.0), (lo + hi) / 2.0)
    };
    if light {
        Theme {
            backdrop: Backdrop::Solid,
            tint: at(h, 0.5, 96.0),
            wash: None,
            ink: at(h, 0.18, 10.0),
            accent: at(h, 0.9, 40.0),
            accent2: at(h + 60.0, 0.6, 40.0),
            sheen: 0.0,
            firm: 0.0,
            border: 0.0,
            shadow: 0.3,
            radius: 32.0,
            soft: 0.0,
            expressive: true,
            container: at(h, 1.0, 90.0),
            on_container: at(h, 0.9, 10.0),
        }
    } else {
        Theme {
            backdrop: Backdrop::Solid,
            tint: at(h, 0.28, 7.0),
            wash: None,
            ink: at(h, 0.25, 92.0),
            accent: at(h, 1.0, 80.0),
            accent2: at(h + 60.0, 0.8, 80.0),
            sheen: 0.0,
            firm: 0.0,
            border: 0.0,
            shadow: 0.4,
            radius: 32.0,
            soft: 0.0,
            expressive: true,
            container: at(h, 0.6, 30.0),
            on_container: at(h, 1.0, 90.0),
        }
    }
}

/// Colours found outside the theme.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Found {
    pub system: Option<Rgba>,
    pub wallpaper: Option<Rgba>,
    pub artwork: Option<Rgba>,
    /// What lies behind the island is bright. Liquid glass turns light then,
    /// with dark words on it.
    pub bright: bool,
}

impl Found {
    /// Takes note of how bright it is behind the island, 0 to 1. Whether
    /// `bright` has changed; a shade in between leaves it as it is.
    pub fn see(&mut self, light: f32) -> bool {
        let bright = if self.bright { light > 0.5 } else { light > 0.62 };
        std::mem::replace(&mut self.bright, bright) != bright
    }
}

/// The chosen palette normally needs an effect behind the text.
pub fn needs_glass(a: &Appearance) -> bool {
    matches!(built_in(a.theme, &a.custom).backdrop, Backdrop::Blur | Backdrop::Liquid)
}

/// Host blur and the self-sampled lens have independent requirements.
/// A failed effect must never leave its low-alpha paint over raw desktop text.
/// The intentionally clear theme does not request either effect.
pub fn desktop_theme(a: &Appearance, found: &Found, host_blur: bool, capture: bool) -> Theme {
    let mut t = resolve(a, &Found { bright: capture && found.bright, ..*found });
    if (t.backdrop == Backdrop::Blur && !host_blur)
        || (t.backdrop == Backdrop::Liquid && !capture)
        || (t.backdrop == Backdrop::Clear && a.theme != ThemeId::Transparent && !host_blur)
    {
        t.backdrop = Backdrop::Solid;
        t.tint = t.tint.alpha(1.0);
        t.wash = t.wash.map(|c| c.alpha(1.0));
    }
    t
}

/// The chosen theme with the user's own settings on top.
pub fn resolve(a: &Appearance, found: &Found) -> Theme {
    let mut t = built_in(a.theme, &a.custom);
    if t.backdrop == Backdrop::Liquid && found.bright {
        let dark = Rgba::rgb(0x101114);
        t = Theme { tint: Rgba::WHITE.alpha(0.34), ink: dark, accent: dark, accent2: dark, ..t };
    }
    let picked = match a.accent {
        AccentSource::Theme => None,
        AccentSource::System => found.system,
        AccentSource::Wallpaper => found.wallpaper,
        AccentSource::Artwork => found.artwork,
    };
    if let Some(c) = picked {
        if t.expressive {
            // Dynamic colour: the whole scheme follows the picked colour.
            t = tonal(c, t.is_light());
        } else {
            let c = readable_on(c, t.tint);
            t.accent = c;
            t.accent2 = c.mix(t.ink, 0.45);
        }
    }
    if t.backdrop != Backdrop::Solid {
        // 0.5 is the theme's own density; the ends are a third and solid.
        let own = f32::from(t.tint.3) / 255.0;
        let k = a.opacity;
        let dense = |own: f32| if k <= 0.5 { own * (0.3 + 1.4 * k) } else { own + (1.0 - own) * (k - 0.5) * 2.0 };
        t.tint = t.tint.alpha(dense(own));
        // From ultra clear to fully tinted, as Apple's slider.
        t.soft = if k <= 0.5 { 1.5 + (t.soft - 1.5) * 2.0 * k } else { t.soft + 12.0 * (k - 0.5) * 2.0 };
        t.wash = t.wash.map(|w| w.alpha(dense(f32::from(w.3) / 255.0)));
        if !a.blur && matches!(t.backdrop, Backdrop::Blur | Backdrop::Liquid) {
            t.backdrop = Backdrop::Clear;
            t.tint = t.tint.alpha((f32::from(t.tint.3) / 255.0).max(0.82));
        }
    }
    if matches!(t.backdrop, Backdrop::Blur | Backdrop::Clear) {
        // However thin it is wanted, words are read over the brightest page,
        // on a card and on a button too: it gets no thinner than that, and
        // pale words grow stronger with it.
        let on = |bed: Rgba, c: Rgba| bed.mix(c.alpha(1.0), f32::from(c.3) / 255.0);
        let own = t.accent;
        let card = loop {
            let card = on(t.ground(), t.card());
            // Towards the ink, which is what stands out here.
            t.accent = (0..=25).map(|i| own.mix(t.ink, i as f32 / 25.0)).find(|c| c.contrast(card).min(c.contrast(t.ground())) >= 3.3).unwrap_or(t.ink);
            let button = on(card, if t.expressive { t.container } else { t.accent.alpha(0.24) });
            if t.ink.contrast(button) >= 3.1 || t.tint.3 == 255 {
                break card;
            }
            t.tint = t.tint.alpha(f32::from(t.tint.3) / 255.0 + 0.01);
        };
        t.wash = t.wash.map(|w| w.alpha(f32::from(w.3.max(t.tint.3)) / 255.0));
        while t.firm < 1.0 && on(card, t.dim()).contrast(card) < 3.05 {
            t.firm = (t.firm + 0.05).min(1.0);
        }
    }
    if !t.expressive {
        t.container = t.accent.alpha(0.24);
        t.on_container = t.ink;
    }
    t.radius = (t.radius * a.corner_radius).clamp(0.0, 44.0);
    t.border *= a.border;
    t.shadow *= a.shadow;
    t.sheen *= a.reflection;
    t
}

#[cfg(test)]
mod tests {
    use super::*;

    fn over(top: Rgba, under: Rgba) -> Rgba {
        under.mix(top.alpha(1.0), f32::from(top.3) / 255.0)
    }

    #[test]
    fn lens_without_host_blur_and_failure_without_transparency() {
        let found = Found { bright: true, ..Default::default() };
        for theme in ThemeId::ALL {
            for opacity in [0.0, 0.5, 1.0] {
                let a = Appearance { theme, opacity, ..Default::default() };
                let normal = resolve(&a, &found);
                assert_eq!(desktop_theme(&a, &found, true, true), normal);
                let fallback = desktop_theme(&a, &found, false, false);
                if theme == ThemeId::Transparent {
                    assert_eq!(fallback, normal);
                } else {
                    assert_eq!(fallback.backdrop, Backdrop::Solid, "{theme:?}");
                    assert_eq!(fallback.tint.3, 255);
                    assert!(fallback.wash.is_none_or(|c| c.3 == 255));
                    assert!(fallback.ink.contrast(fallback.tint) >= 4.5);
                }
                let ten = desktop_theme(&a, &found, false, true);
                if theme == ThemeId::LiquidGlass {
                    assert!(ten.is_light());
                    assert_eq!(ten.toward(&fallback, 0.1).tint.3, 255);
                    assert_eq!(ten.backdrop, Backdrop::Liquid);
                    assert_eq!(desktop_theme(&a, &found, true, false), fallback);
                    assert_eq!(desktop_theme(&Appearance { blur: false, ..a }, &found, false, false).tint.3, 255);
                } else {
                    assert_eq!(ten, fallback);
                }
            }
        }
    }

    #[test]
    fn words_read_on_every_theme() {
        for id in ThemeId::ALL {
            let t = resolve(&Appearance { theme: id, ..Default::default() }, &Found::default());
            // On its own colour; glass is judged without what is behind it.
            let bg = t.tint.alpha(1.0);
            assert!(t.ink.contrast(bg) >= 7.0, "{id:?}: ink {}", t.ink.contrast(bg));
            assert!(over(t.dim(), bg).contrast(bg) >= 4.5, "{id:?}: dim words");
            assert!(t.accent.contrast(bg) >= 4.5, "{id:?}: accent {}", t.accent.contrast(bg));
            assert!(t.on_accent().contrast(t.accent) >= 4.5, "{id:?}: words on the accent");
        }
    }

    #[test]
    fn words_read_however_clear_the_glass_is_wanted() {
        for id in ThemeId::ALL.into_iter().filter(|id| *id != ThemeId::LiquidGlass) {
            for opacity in [0.0, 0.2, 0.35, 0.5, 0.8] {
                let t = resolve(&Appearance { theme: id, opacity, ..Default::default() }, &Found::default());
                let bg = t.ground();
                assert!(t.ink.contrast(bg) >= 4.1, "{id:?} {opacity}: ink {}", t.ink.contrast(bg));
                assert!(over(t.dim(), bg).contrast(bg) >= 3.0, "{id:?} {opacity}: dim words {}", over(t.dim(), bg).contrast(bg));
                assert!(t.accent.contrast(bg) >= 3.0, "{id:?} {opacity}: accent");
            }
        }
    }

    #[test]
    fn words_read_through_glass_whatever_the_desktop_is() {
        for id in ThemeId::ALL.into_iter().filter(|id| *id != ThemeId::LiquidGlass) {
            let t = resolve(&Appearance { theme: id, ..Default::default() }, &Found::default());
            let bg = t.ground();
            assert!(t.ink.contrast(bg) >= 4.5, "{id:?}: ink {}", t.ink.contrast(bg));
            assert!(over(t.dim(), bg).contrast(bg) >= 3.0, "{id:?}: dim words {}", over(t.dim(), bg).contrast(bg));
            assert!(t.warn().contrast(bg) >= 3.0, "{id:?}: warning {}", t.warn().contrast(bg));
            assert!(t.accent.contrast(bg) >= 3.0, "{id:?}: accent {}", t.accent.contrast(bg));
            assert!(DANGER.contrast(Rgba::WHITE) >= 4.5);
            // On its own colour hints can be read as well.
            let own = t.tint.alpha(1.0);
            assert!(over(t.faint(), own).contrast(own) >= 3.0, "{id:?}: hints {}", over(t.faint(), own).contrast(own));
            let (r, g) = (t.warn().0, t.warn().1);
            assert!(r > g, "{id:?}: still red, {}", t.warn());
        }
    }

    #[test]
    fn liquid_glass_turns_light_over_bright_pages() {
        let a = Appearance { theme: ThemeId::LiquidGlass, ..Default::default() };
        let (dark, light) = (resolve(&a, &Found::default()), resolve(&a, &Found { bright: true, ..Default::default() }));
        assert!(!dark.is_light() && light.is_light());
        assert!(light.on_accent().contrast(light.accent) >= 7.0);
        let at = |opacity| resolve(&Appearance { opacity, ..a.clone() }, &Found::default()).soft;
        assert!(at(0.0) < 2.0 && at(0.5) == 9.0 && at(1.0) > 20.0);
        let mut f = Found::default();
        assert!(!f.see(0.6) && f.see(0.7) && !f.see(0.55) && f.see(0.45) && !f.bright);
        // The other themes don't care.
        let o = Appearance::default();
        assert_eq!(resolve(&o, &Found { bright: true, ..Default::default() }), resolve(&o, &Found::default()));
    }

    #[test]
    fn a_found_colour_becomes_the_accent_only_when_asked() {
        let found = Found { artwork: Some(Rgba::rgb(0xE04040)), ..Default::default() };
        let mut a = Appearance::default();
        let own = resolve(&a, &found).accent;
        a.accent = AccentSource::Artwork;
        assert_ne!(resolve(&a, &found).accent, own);
        assert_eq!(resolve(&a, &Found::default()).accent, own, "nothing found: the theme's own");
    }

    #[test]
    fn density_runs_from_thin_to_solid_and_the_middle_is_the_theme() {
        let at = |opacity| resolve(&Appearance { opacity, ..Default::default() }, &Found::default()).tint.3;
        assert!(at(0.0) < at(0.5) && at(0.5) < at(1.0));
        assert_eq!(at(0.5), 0xA4);
        assert_eq!(at(1.0), 255);
    }

    #[test]
    fn an_expressive_scheme_reads_well_whatever_colour_it_grows_from() {
        for light in [false, true] {
            for hue in (0..360).step_by(15) {
                for seed in [Rgba::from_hsl(hue as f32, 0.9, 0.5), Rgba::from_hsl(hue as f32, 0.3, 0.3)] {
                    let t = tonal(seed, light);
                    assert!(t.ink.contrast(t.tint) >= 7.0, "words {hue} {light}");
                    assert!(t.on_container.contrast(t.container) >= 4.5, "chosen {hue} {light}");
                    assert!(t.accent.contrast(t.tint) >= 3.0, "accent {hue} {light}: {}", t.accent.contrast(t.tint));
                    assert!(t.on_accent().contrast(t.accent) >= 4.5, "on accent {hue} {light}");
                    assert_eq!(t.is_light(), light);
                }
            }
        }
        // Grey stays grey.
        let g = tonal(Rgba::rgb(0x808080), false);
        let (_, s, _) = g.container.to_hsl();
        assert!(s < 0.02);
    }

    #[test]
    fn a_picked_colour_recolours_the_whole_expressive_scheme() {
        let a = Appearance { theme: ThemeId::Expressive, accent: AccentSource::System, ..Default::default() };
        let green = resolve(&a, &Found { system: Some(Rgba::rgb(0x1E8E3E)), ..Default::default() });
        let (h, ..) = green.container.to_hsl();
        assert!((100.0..160.0).contains(&h), "{h}");
        assert!(green.expressive);
        let (th, ..) = green.tint.to_hsl();
        assert!((100.0..160.0).contains(&th));
    }
}
