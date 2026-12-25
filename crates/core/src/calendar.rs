//! Dates, without a library: the Gregorian calendar, weeks from Monday.

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Date {
    pub year: i32,
    /// 1 to 12.
    pub month: u32,
    pub day: u32,
}

/// Local wall-clock time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Moment {
    pub date: Date,
    pub hour: u32,
    pub minute: u32,
    pub second: u32,
}

/// Before the clock was asked.
impl Default for Moment {
    fn default() -> Self {
        Self { date: Date::new(2000, 1, 1), hour: 0, minute: 0, second: 0 }
    }
}

impl Moment {
    pub fn clock(&self, h24: bool, seconds: bool) -> String {
        let h = if h24 { self.hour } else { (self.hour + 11) % 12 + 1 };
        let mut s = if h24 { format!("{h:02}:{:02}", self.minute) } else { format!("{h}:{:02}", self.minute) };
        if seconds {
            s.push_str(&format!(":{:02}", self.second));
        }
        if !h24 {
            s.push_str(if self.hour < 12 { " AM" } else { " PM" });
        }
        s
    }
}

pub fn is_leap(y: i32) -> bool {
    y % 4 == 0 && (y % 100 != 0 || y % 400 == 0)
}

pub fn days_in_month(y: i32, m: u32) -> u32 {
    match m {
        2 => 28 + u32::from(is_leap(y)),
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

impl Date {
    pub const fn new(year: i32, month: u32, day: u32) -> Self {
        Self { year, month, day }
    }

    /// Days since 1 January 1970.
    pub fn days(self) -> i64 {
        let y = i64::from(self.year) - i64::from(self.month <= 2);
        let era = y.div_euclid(400);
        let yoe = y.rem_euclid(400);
        let mp = i64::from((self.month + 9) % 12);
        let doy = (153 * mp + 2) / 5 + i64::from(self.day) - 1;
        era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468
    }

    /// 0 is Monday.
    pub fn weekday(self) -> usize {
        (self.days() + 3).rem_euclid(7) as usize
    }

    /// ISO week number.
    pub fn week(self) -> u32 {
        // The week belongs to the year its Thursday is in.
        let thursday = self.days() - self.weekday() as i64 + 3;
        let mut year = self.year;
        if thursday < Date::new(year, 1, 1).days() {
            year -= 1;
        } else if thursday >= Date::new(year + 1, 1, 1).days() {
            year += 1;
        }
        ((thursday - Date::new(year, 1, 1).days()) / 7 + 1) as u32
    }

    /// 1 for New Year's Day.
    pub fn day_of_year(self) -> u32 {
        (self.days() - Date::new(self.year, 1, 1).days() + 1) as u32
    }

    pub fn next(self) -> Date {
        if self.day < days_in_month(self.year, self.month) {
            return Date { day: self.day + 1, ..self };
        }
        let (year, month) = self.month_away(1);
        Date::new(year, month, 1)
    }

    pub fn before(self) -> Date {
        if self.day > 1 {
            return Date { day: self.day - 1, ..self };
        }
        let (year, month) = self.month_away(-1);
        Date::new(year, month, days_in_month(year, month))
    }

    /// The month `by` months away.
    pub fn month_away(self, by: i32) -> (i32, u32) {
        let m = self.year * 12 + self.month as i32 - 1 + by;
        (m.div_euclid(12), m.rem_euclid(12) as u32 + 1)
    }
}

/// The days of a month in rows of seven from Monday; `None` outside it.
pub fn month_grid(year: i32, month: u32) -> Vec<[Option<u32>; 7]> {
    let first = Date::new(year, month, 1).weekday();
    let n = days_in_month(year, month) as usize;
    let rows = (first + n).div_ceil(7);
    let day = |cell: usize| (cell >= first && cell < first + n).then(|| (cell - first + 1) as u32);
    (0..rows).map(|r| std::array::from_fn(|c| day(r * 7 + c))).collect()
}

const MONTHS: [&str; 12] = ["month.1", "month.2", "month.3", "month.4", "month.5", "month.6", "month.7", "month.8", "month.9", "month.10", "month.11", "month.12"];
const DAYS: [&str; 7] = ["day.1", "day.2", "day.3", "day.4", "day.5", "day.6", "day.7"];
const DAYS_SHORT: [&str; 7] = ["day.s1", "day.s2", "day.s3", "day.s4", "day.s5", "day.s6", "day.s7"];

const DAYS_MEDIUM: [&str; 7] = ["day.m1", "day.m2", "day.m3", "day.m4", "day.m5", "day.m6", "day.m7"];

/// Language keys.
pub fn month_key(m: u32) -> &'static str {
    MONTHS[(m.clamp(1, 12) - 1) as usize]
}
pub fn day_key(weekday: usize) -> &'static str {
    DAYS[weekday % 7]
}
pub fn day_medium_key(weekday: usize) -> &'static str {
    DAYS_MEDIUM[weekday % 7]
}
pub fn day_short_key(weekday: usize) -> &'static str {
    DAYS_SHORT[weekday % 7]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_days_fall_where_they_should() {
        assert_eq!(Date::new(1970, 1, 1).days(), 0);
        assert_eq!(Date::new(2000, 3, 1).days(), 11_017);
        assert_eq!(Date::new(2026, 12, 16).weekday(), 2, "a Wednesday");
        assert_eq!(Date::new(1923, 10, 29).weekday(), 0, "a Monday");
        assert_eq!(Date::new(2024, 2, 29).weekday(), 3);
        assert_eq!((Date::new(2026, 12, 31).next(), Date::new(2024, 3, 1).before()), (Date::new(2027, 1, 1), Date::new(2024, 2, 29)));
    }

    #[test]
    fn weeks_follow_iso() {
        assert_eq!(Date::new(2026, 1, 1).week(), 1);
        assert_eq!(Date::new(2021, 1, 3).week(), 53);
        assert_eq!(Date::new(2024, 12, 30).week(), 1);
        assert_eq!(Date::new(2026, 12, 16).week(), 51);
        assert_eq!((Date::new(2024, 12, 31).day_of_year(), Date::new(2026, 12, 17).day_of_year()), (366, 351));
    }

    #[test]
    fn the_grid_holds_every_day_once() {
        for y in 2023..2029 {
            for m in 1..=12 {
                let days: Vec<u32> = month_grid(y, m).into_iter().flatten().flatten().collect();
                assert_eq!(days, (1..=days_in_month(y, m)).collect::<Vec<_>>());
            }
        }
        assert_eq!(month_grid(2027, 2).len(), 4, "February 2027 fits in four weeks");
    }

    #[test]
    fn months_wrap_around_years() {
        let d = Date::new(2026, 12, 16);
        assert_eq!((d.month_away(1), d.month_away(-12), d.month_away(-24)), ((2027, 1), (2025, 12), (2024, 12)));
    }

    #[test]
    fn clocks() {
        let at = |hour| Moment { date: Date::new(2026, 1, 1), hour, minute: 5, second: 9 };
        assert_eq!(at(0).clock(true, false), "00:05");
        assert_eq!(at(0).clock(false, false), "12:05 AM");
        assert_eq!(at(13).clock(false, true), "1:05:09 PM");
    }
}
