//! Colours: mixing, contrast, and picking an accent out of a picture.
//!
//! `accent_from_pixels` and `readable_on` are adapted from PixelPerch (MIT);
//! see COMPONENT_MAP.md.

use serde::{Deserialize, Deserializer, Serialize, Serializer, de::Error};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Rgba(pub u8, pub u8, pub u8, pub u8);

impl Rgba {
    pub const WHITE: Rgba = Rgba(255, 255, 255, 255);
    pub const BLACK: Rgba = Rgba(0, 0, 0, 255);

    pub const fn rgb(hex: u32) -> Self {
        Rgba((hex >> 16) as u8, (hex >> 8) as u8, hex as u8, 255)
    }
    /// The same colour at opacity `a` (0 to 1).
    pub fn alpha(self, a: f32) -> Self {
        Rgba(self.0, self.1, self.2, (a.clamp(0.0, 1.0) * 255.0).round() as u8)
    }
    /// This colour's own opacity times `k`.
    pub fn fade(self, k: f32) -> Self {
        self.alpha(f32::from(self.3) / 255.0 * k)
    }
    /// `t` of the way to `to`, opacity included.
    pub fn mix(self, to: Rgba, t: f32) -> Self {
        let m = |a: u8, b: u8| (f32::from(a) + (f32::from(b) - f32::from(a)) * t.clamp(0.0, 1.0)).round() as u8;
        Rgba(m(self.0, to.0), m(self.1, to.1), m(self.2, to.2), m(self.3, to.3))
    }
    /// How bright it looks, 0 (black) to 1 (white).
    pub fn luminance(self) -> f32 {
        let lin = |v: u8| {
            let v = f32::from(v) / 255.0;
            if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
        };
        0.2126 * lin(self.0) + 0.7152 * lin(self.1) + 0.0722 * lin(self.2)
    }
    /// WCAG contrast, 1 to 21.
    pub fn contrast(self, other: Rgba) -> f32 {
        let (a, b) = (self.luminance() + 0.05, other.luminance() + 0.05);
        a.max(b) / a.min(b)
    }
    pub fn from_hsl(h: f32, s: f32, l: f32) -> Self {
        let a = s * l.min(1.0 - l);
        let f = |n: f32| {
            let k = (n + h / 30.0).rem_euclid(12.0);
            ((l - a * (k - 3.0).min(9.0 - k).clamp(-1.0, 1.0)) * 255.0).round() as u8
        };
        Rgba(f(0.0), f(8.0), f(4.0), 255)
    }
    /// Hue in degrees, saturation and lightness, 0 to 1.
    pub fn to_hsl(self) -> (f32, f32, f32) {
        let [r, g, b] = [self.0, self.1, self.2].map(|c| f32::from(c) / 255.0);
        let (hi, lo) = (r.max(g).max(b), r.min(g).min(b));
        let l = (hi + lo) / 2.0;
        let d = hi - lo;
        if d < 1e-5 {
            return (0.0, 0.0, l);
        }
        let s = d / (1.0 - (2.0 * l - 1.0).abs());
        let h = if hi == r {
            ((g - b) / d).rem_euclid(6.0)
        } else if hi == g {
            (b - r) / d + 2.0
        } else {
            (r - g) / d + 4.0
        };
        (h * 60.0, s.clamp(0.0, 1.0), l)
    }

    /// `#RRGGBB` or `#RRGGBBAA`.
    pub fn parse(s: &str) -> Option<Self> {
        let h = s.trim().strip_prefix('#')?;
        let v = u32::from_str_radix(h, 16).ok()?;
        match h.len() {
            6 => Some(Rgba::rgb(v)),
            8 => Some(Rgba((v >> 24) as u8, (v >> 16) as u8, (v >> 8) as u8, v as u8)),
            _ => None,
        }
    }
}

impl std::fmt::Display for Rgba {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "#{:02X}{:02X}{:02X}", self.0, self.1, self.2)?;
        if self.3 != 255 { write!(f, "{:02X}", self.3) } else { Ok(()) }
    }
}

impl Serialize for Rgba {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for Rgba {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        Rgba::parse(&s).ok_or_else(|| D::Error::custom(format!("not a colour: {s:?}")))
    }
}

fn to_hsv(r: f32, g: f32, b: f32) -> (f32, f32, f32) {
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    let d = max - min;
    let h = if d == 0.0 {
        0.0
    } else if max == r {
        60.0 * ((g - b) / d).rem_euclid(6.0)
    } else if max == g {
        60.0 * ((b - r) / d + 2.0)
    } else {
        60.0 * ((r - g) / d + 4.0)
    };
    (h, if max == 0.0 { 0.0 } else { d / max }, max)
}

fn from_hsv(h: f32, s: f32, v: f32) -> Rgba {
    let f = |n: f32| {
        let k = (n + h / 60.0).rem_euclid(6.0);
        ((v - v * s * k.min(4.0 - k).clamp(0.0, 1.0)) * 255.0).round() as u8
    };
    Rgba(f(5.0), f(3.0), f(1.0), 255)
}

/// A bright, saturated accent from BGRA pixels; `None` for grey pictures.
/// Each pixel counts by its saturation squared, so colourful parts win over
/// grey backgrounds.
pub fn accent_from_pixels(bgra: &[u8]) -> Option<Rgba> {
    const MIN_SATURATION: f32 = 0.12;
    let (mut sum, mut weight, mut sat, mut n) = ([0f32; 3], 0f32, 0f32, 0f32);
    for px in bgra.as_chunks::<4>().0.iter() {
        let c = [f32::from(px[2]) / 255.0, f32::from(px[1]) / 255.0, f32::from(px[0]) / 255.0];
        let (_, s, v) = to_hsv(c[0], c[1], c[2]);
        let w = s * s * v;
        for i in 0..3 {
            sum[i] += c[i] * w;
        }
        weight += w;
        sat += s;
        n += 1.0;
    }
    if n == 0.0 || weight == 0.0 || sat / n < MIN_SATURATION {
        return None;
    }
    let (h, s, v) = to_hsv(sum[0] / weight, sum[1] / weight, sum[2] / weight);
    Some(from_hsv(h, s.clamp(0.45, 0.85), v.max(0.92)))
}

/// `accent` made lighter or darker until it reads on `bg` at 4.5:1.
pub fn readable_on(accent: Rgba, bg: Rgba) -> Rgba {
    stands_out(accent, bg, 4.5)
}

/// The same until it reads at `least`:1.
pub fn stands_out(accent: Rgba, bg: Rgba, least: f32) -> Rgba {
    let toward = if bg.luminance() < 0.4 { Rgba::WHITE } else { Rgba::BLACK };
    (0..=50).map(|i| accent.mix(toward, i as f32 / 50.0)).find(|c| c.contrast(bg) >= least).unwrap_or(toward)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_survive_being_written_and_read() {
        for c in [Rgba(1, 2, 3, 255), Rgba(250, 0, 9, 128)] {
            assert_eq!(Rgba::parse(&c.to_string()), Some(c));
        }
        assert_eq!(Rgba::parse("#12"), None);
        assert_eq!(Rgba::parse("red"), None);
    }

    #[test]
    fn colourful_parts_win_over_grey() {
        let mut px = [128u8, 128, 128, 255].repeat(60);
        px.extend([20u8, 30, 230, 255].repeat(40)); // red, as BGRA
        let c = accent_from_pixels(&px).unwrap();
        assert!(c.0 > 200 && c.1 < 150 && c.2 < 150, "{c}");
        assert_eq!(accent_from_pixels(&[90u8, 90, 90, 255].repeat(50)), None, "grey has none");
        assert_eq!(accent_from_pixels(&[]), None);
    }

    #[test]
    fn accents_are_always_readable() {
        for bg in [Rgba::rgb(0x101418), Rgba::rgb(0xF4F4F0), Rgba::BLACK] {
            for a in [Rgba::rgb(0x000080), Rgba::rgb(0xFFFF66), Rgba::rgb(0x777777)] {
                assert!(readable_on(a, bg).contrast(bg) >= 4.5);
            }
        }
    }

    #[test]
    fn hsl_makes_the_primary_colours() {
        assert_eq!(Rgba::from_hsl(0.0, 1.0, 0.5), Rgba::rgb(0xFF0000));
        assert_eq!(Rgba::from_hsl(120.0, 1.0, 0.5), Rgba::rgb(0x00FF00));
        assert_eq!(Rgba::from_hsl(240.0, 1.0, 0.5), Rgba::rgb(0x0000FF));
    }
}
