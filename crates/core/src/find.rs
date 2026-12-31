//! Finding things by a few letters, and small sums.

/// Letters as they are compared: "İŞIK", "ışık" and "isik" are one word.
pub fn plain(s: &str) -> String {
    s.chars()
        .flat_map(char::to_lowercase)
        .filter_map(|c| {
            Some(match c {
                'ı' | 'î' | 'í' => 'i',
                'ş' => 's',
                'ğ' => 'g',
                'ü' | 'û' => 'u',
                'ö' => 'o',
                'ç' => 'c',
                'â' | 'á' | 'à' | 'ä' => 'a',
                'é' | 'è' | 'ê' => 'e',
                // What is left of "İ" in lower case.
                '\u{307}' => return None,
                c => c,
            })
        })
        .collect()
}

/// How well `name` answers `query`, both plain; `None` when it doesn't.
pub fn score(query: &str, name: &str) -> Option<i32> {
    if query.is_empty() {
        return None;
    }
    let short = -(name.chars().count().min(60) as i32);
    if name == query {
        return Some(1000);
    }
    if name.starts_with(query) {
        return Some(800 + short);
    }
    let starts = |i: usize| i == 0 || !name[..i].chars().next_back().is_some_and(char::is_alphanumeric);
    if name.match_indices(query).any(|(i, _)| starts(i)) {
        return Some(600 + short);
    }
    if name.contains(query) {
        return Some(400 + short);
    }
    // The first letters of its words: "vsc" for "Visual Studio Code".
    let firsts: String = name.split(|c: char| !c.is_alphanumeric()).filter_map(|w| w.chars().next()).collect();
    if query.len() > 1 && firsts.starts_with(query) {
        return Some(300 + short);
    }
    // Every word of the query somewhere.
    let mut words = query.split_whitespace();
    (query.contains(' ') && words.all(|w| name.contains(w))).then_some(200 + short)
}

/// The value of a sum such as "12,5 * (3 + 4)"; `None` when it isn't one.
pub fn sum(text: &str) -> Option<f64> {
    if !text.chars().any(|c| "+-*/x×÷%^".contains(c)) || !text.chars().any(|c| c.is_ascii_digit()) {
        return None;
    }
    let mut p = Sum { s: text.chars().filter(|c| !c.is_whitespace()).map(|c| if c == ',' { '.' } else { c }).collect(), at: 0, deep: 0 };
    let v = p.add()?;
    (p.at == p.s.len() && v.is_finite()).then_some(v)
}

struct Sum {
    s: Vec<char>,
    at: usize,
    deep: u32,
}

impl Sum {
    fn next(&mut self, of: &str) -> Option<char> {
        let c = *self.s.get(self.at).filter(|c| of.contains(**c))?;
        self.at += 1;
        Some(c)
    }
    fn add(&mut self) -> Option<f64> {
        let mut v = self.times()?;
        while let Some(c) = self.next("+-") {
            let w = self.times()?;
            v = if c == '+' { v + w } else { v - w };
        }
        Some(v)
    }
    fn times(&mut self) -> Option<f64> {
        let mut v = self.power()?;
        while let Some(c) = self.next("*x×/÷") {
            let w = self.power()?;
            v = if "/÷".contains(c) { v / w } else { v * w };
        }
        Some(v)
    }
    fn power(&mut self) -> Option<f64> {
        let v = self.one()?;
        if self.next("^").is_some() { Some(v.powf(self.power()?)) } else { Some(v) }
    }
    fn one(&mut self) -> Option<f64> {
        self.deep += 1;
        if self.deep > 200 {
            return None;
        }
        let v = if self.next("-").is_some() {
            // The power comes first: -2^2 is -4.
            -self.power()?
        } else if self.next("(").is_some() {
            let v = self.add()?;
            self.next(")")?;
            v
        } else {
            let from = self.at;
            while self.next("0123456789.").is_some() {}
            self.s[from..self.at].iter().collect::<String>().parse().ok()?
        };
        Some(if self.next("%").is_some() { v / 100.0 } else { v })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn turkish_letters_are_found_without_them() {
        assert_eq!(plain("İŞIK Çöğü"), "isik cogu");
        assert!(score("gorev", &plain("Görev Yöneticisi")).is_some());
    }

    #[test]
    fn better_answers_come_first() {
        let s = |q: &str, n: &str| score(q, &plain(n));
        assert!(s("code", "Code") > s("code", "Codecs"));
        assert!(s("code", "Codecs") > s("code", "Visual Studio Code"));
        assert!(s("code", "Visual Studio Code") > s("code", "Barcode"));
        assert!(s("vsc", "Visual Studio Code").is_some());
        assert!(s("studio roblox", "Roblox Studio").is_some());
        assert_eq!(s("xyz", "Roblox Studio"), None);
    }

    #[test]
    fn sums() {
        assert_eq!(sum("12,5 * (3 + 4)"), Some(87.5));
        assert_eq!(sum("200 * 18%"), Some(36.0));
        assert_eq!(sum("2^3^2 - -1"), Some(513.0));
        assert_eq!((sum("-2^2"), sum("2^-1"), sum("-(1+2)*3")), (Some(-4.0), Some(0.5), Some(-9.0)));
        for s in ["code", "12", "1/0", "3 +", "(1+2", "a+b"] {
            assert_eq!(sum(s), None, "{s}");
        }
    }
}
