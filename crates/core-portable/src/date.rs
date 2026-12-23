//! Calendrier grégorien et textes français.

pub const DAYS: [&str; 7] = [
    "lundi", "mardi", "mercredi", "jeudi", "vendredi", "samedi", "dimanche",
];
pub const MONTHS: [&str; 12] = [
    "janvier",
    "février",
    "mars",
    "avril",
    "mai",
    "juin",
    "juillet",
    "août",
    "septembre",
    "octobre",
    "novembre",
    "décembre",
];

/// Date et heure locales. Le mois va de 1 à 12.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Moment {
    pub year: i32,
    pub month: u32,
    pub day: u32,
    pub hour: u32,
    pub minute: u32,
    pub second: u32,
}

impl Moment {
    pub fn date(year: i32, month: u32, day: u32) -> Self {
        Self {
            year,
            month,
            day,
            ..Default::default()
        }
    }

    /// Jours depuis le 1er janvier 1970.
    pub fn days(&self) -> i64 {
        let y = i64::from(self.year) - i64::from(self.month <= 2);
        let m = i64::from(self.month);
        let era = y.div_euclid(400);
        let yoe = y - era * 400;
        let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + i64::from(self.day) - 1;
        era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468
    }

    pub fn minutes(&self) -> i64 {
        self.days() * 1440 + i64::from(self.hour * 60 + self.minute)
    }

    pub fn from_days(days: i64) -> Self {
        let z = days + 719_468;
        let era = z.div_euclid(146_097);
        let doe = z - era * 146_097;
        let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let month = (if mp < 10 { mp + 3 } else { mp - 9 }) as u32;
        Self::date(
            (yoe + era * 400 + i64::from(month <= 2)) as i32,
            month,
            (doy - (153 * mp + 2) / 5 + 1) as u32,
        )
    }

    pub fn from_minutes(minutes: i64) -> Self {
        let m = minutes.rem_euclid(1440) as u32;
        Self {
            hour: m / 60,
            minute: m % 60,
            ..Self::from_days(minutes.div_euclid(1440))
        }
    }

    /// 0 pour lundi.
    pub fn weekday(&self) -> usize {
        (self.days() + 3).rem_euclid(7) as usize
    }

    pub fn month_length(&self) -> u32 {
        let (y, m) = if self.month == 12 {
            (self.year + 1, 1)
        } else {
            (self.year, self.month + 1)
        };
        (Self::date(y, m, 1).days() - Self::date(self.year, self.month, 1).days()) as u32
    }

    pub fn valid(&self) -> bool {
        (1..=9999).contains(&self.year)
            && (1..=12).contains(&self.month)
            && self.day >= 1
            && self.day <= self.month_length()
            && self.hour < 24
            && self.minute < 60
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_connues() {
        let d = Moment::date(2026, 12, 22);
        assert_eq!((DAYS[d.weekday()], d.month_length()), ("mardi", 31));
        assert_eq!(Moment::date(1970, 1, 1).days(), 0);
        assert_eq!(Moment::date(2028, 2, 1).month_length(), 29);
        assert_eq!(Moment::date(2100, 2, 1).month_length(), 28);
        for n in (-700_000..800_000).step_by(733) {
            let m = Moment::from_days(n);
            assert!(m.days() == n && m.valid());
        }
        let m = Moment {
            hour: 23,
            minute: 59,
            ..d
        };
        assert_eq!(Moment::from_minutes(m.minutes()), m);
        assert!(!Moment::date(2026, 2, 30).valid() && !Moment::date(2026, 13, 1).valid());
    }
}
