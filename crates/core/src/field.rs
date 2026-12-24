//! A piece of text being typed, and where the caret is in it.

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Field {
    pub text: String,
    /// In bytes, always between two characters.
    pub caret: usize,
    /// Everything is selected: the next key replaces it.
    pub all: bool,
}

impl Field {
    /// Longer pastes are cut.
    pub const MAX: usize = 20_000;

    pub fn of(text: impl Into<String>) -> Self {
        let text = text.into();
        Self { caret: text.len(), text, all: false }
    }

    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }

    pub fn take(&mut self) -> String {
        std::mem::take(self).text
    }

    fn drop_selected(&mut self) -> bool {
        let all = std::mem::take(&mut self.all);
        if all {
            self.text.clear();
            self.caret = 0;
        }
        all
    }

    /// Puts `s` at the caret; on one line unless `lines`.
    pub fn insert(&mut self, s: &str, lines: bool) {
        self.drop_selected();
        let room = Self::MAX.saturating_sub(self.text.len());
        let mut clean = String::new();
        for c in s.replace("\r\n", "\n").chars() {
            let c = match c {
                '\n' if lines => c,
                '\n' | '\r' | '\t' => ' ',
                c if c.is_control() => continue,
                c => c,
            };
            if clean.len() + c.len_utf8() > room {
                break;
            }
            clean.push(c);
        }
        self.text.insert_str(self.caret, &clean);
        self.caret += clean.len();
    }

    pub fn backspace(&mut self) {
        if !self.drop_selected()
            && let Some(c) = self.text[..self.caret].chars().next_back()
        {
            self.caret -= c.len_utf8();
            self.text.remove(self.caret);
        }
    }

    pub fn delete(&mut self) {
        if !self.drop_selected() && self.caret < self.text.len() {
            self.text.remove(self.caret);
        }
    }

    pub fn left(&mut self) {
        if std::mem::take(&mut self.all) {
            self.caret = 0;
        } else if let Some(c) = self.text[..self.caret].chars().next_back() {
            self.caret -= c.len_utf8();
        }
    }

    pub fn right(&mut self) {
        if std::mem::take(&mut self.all) {
            self.caret = self.text.len();
        } else if let Some(c) = self.text[self.caret..].chars().next() {
            self.caret += c.len_utf8();
        }
    }

    /// To the start of the line.
    pub fn home(&mut self) {
        self.all = false;
        self.caret = self.text[..self.caret].rfind('\n').map_or(0, |i| i + 1);
    }

    pub fn end(&mut self) {
        self.all = false;
        self.caret = self.text[self.caret..].find('\n').map_or(self.text.len(), |i| self.caret + i);
    }

    /// A line up or down, to the same letter of it.
    pub fn line(&mut self, down: bool) {
        self.all = false;
        let start = self.text[..self.caret].rfind('\n').map_or(0, |i| i + 1);
        let col = self.text[start..self.caret].chars().count();
        let to = if down {
            match self.text[self.caret..].find('\n') {
                Some(i) => self.caret + i + 1,
                None => return self.caret = self.text.len(),
            }
        } else {
            match start.checked_sub(1) {
                Some(before) => self.text[..before].rfind('\n').map_or(0, |i| i + 1),
                None => return self.caret = 0,
            }
        };
        let line = self.text[to..].split('\n').next().unwrap_or("");
        self.caret = to + line.char_indices().nth(col).map_or(line.len(), |(i, _)| i);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn letters_of_two_bytes_stay_whole() {
        let mut f = Field::default();
        f.insert("Işık", false);
        f.left();
        f.left();
        f.backspace();
        assert_eq!(f.text, "Iık");
        f.delete();
        f.insert("ğ", false);
        assert_eq!((f.text.as_str(), f.caret), ("Iğk", 3));
    }

    #[test]
    fn lines_only_where_they_are_wanted() {
        let mut f = Field::default();
        f.insert("a\r\nb\tc\u{7}", false);
        assert_eq!(f.text, "a b c");
        let mut f = Field::of("ilk satır\niki\nüçüncü");
        f.line(false);
        assert_eq!(&f.text[..f.caret], "ilk satır\niki");
        f.home();
        f.line(false);
        assert_eq!(f.caret, 0);
        f.end();
        assert_eq!(&f.text[..f.caret], "ilk satır");
    }

    #[test]
    fn what_is_selected_is_replaced() {
        let mut f = Field::of("eski");
        f.all = true;
        f.insert("y", false);
        assert_eq!(f.text, "y");
        f.all = true;
        f.backspace();
        assert!(f.is_empty());
    }
}
