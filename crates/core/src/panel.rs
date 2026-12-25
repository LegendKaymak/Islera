//! What the panels beside the clock show: the machine's switches, and what
//! programs have told.

/// A wireless network in reach.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Net {
    pub name: String,
    /// What Windows keeps its password under; empty where it knows none.
    pub profile: String,
    /// 0 to 4.
    pub bars: u8,
    pub locked: bool,
    pub on: bool,
}

/// Something that sound can come out of.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Output {
    pub id: String,
    pub name: String,
    pub on: bool,
}

/// `None` is what this machine doesn't have.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Switches {
    pub wifi: Option<bool>,
    pub bluetooth: Option<bool>,
    /// The connection in use.
    pub net: String,
    /// `None` where Windows doesn't let us see them.
    pub nets: Option<Vec<Net>>,
    pub outputs: Vec<Output>,
    /// The screen's, 0 to 1.
    pub light: Option<f32>,
    pub dark: bool,
    pub hears: Option<bool>,
}

/// Something a program has told.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Notice {
    pub id: u32,
    pub app: String,
    /// What opens the program; empty where that is not known.
    pub target: String,
    pub title: String,
    pub body: String,
    /// Seconds since 1970.
    pub at: i64,
}

/// One entry for each network, the strongest and the one in use first.
pub fn tidy(mut nets: Vec<Net>) -> Vec<Net> {
    nets.retain(|n| !n.name.trim().is_empty());
    nets.sort_by(|a, b| b.on.cmp(&a.on).then(a.profile.is_empty().cmp(&b.profile.is_empty())).then(b.bars.cmp(&a.bars)).then(a.name.cmp(&b.name)));
    let mut seen = std::collections::HashSet::new();
    nets.retain(|n| seen.insert(n.name.clone()));
    nets
}

/// How long ago, as it is told.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ago {
    Now,
    Minutes(i64),
    Today,
    Earlier,
}

pub fn ago(at: i64, now: i64, since_midnight: i64) -> Ago {
    match now - at {
        ..60 => Ago::Now,
        s @ 60..3600 => Ago::Minutes(s / 60),
        s if s <= since_midnight => Ago::Today,
        _ => Ago::Earlier,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_network_is_listed_once_and_the_one_in_use_first() {
        let n = |name: &str, bars, on, profile: &str| Net { name: name.into(), bars, on, profile: profile.into(), ..Default::default() };
        let all = tidy(vec![n("Komşu", 4, false, ""), n("Ev", 2, false, "Ev"), n("Ev", 3, true, "Ev"), n("", 4, false, ""), n("Okul", 1, false, "Okul")]);
        assert_eq!(all.iter().map(|n| n.name.as_str()).collect::<Vec<_>>(), ["Ev", "Okul", "Komşu"]);
        assert!(all[0].on);
    }

    #[test]
    fn the_time_is_told_as_one_would() {
        let now = 1_000_000;
        assert_eq!(ago(now + 5, now, 40_000), Ago::Now);
        assert_eq!(ago(now - 59, now, 40_000), Ago::Now);
        assert_eq!(ago(now - 300, now, 40_000), Ago::Minutes(5));
        assert_eq!(ago(now - 30_000, now, 40_000), Ago::Today);
        assert_eq!(ago(now - 41_000, now, 40_000), Ago::Earlier);
    }
}
