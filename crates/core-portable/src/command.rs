//! Phrases comprises par la recherche : rappels, comptes à rebours et ville de la météo.

use crate::date::{MONTHS, Moment};
use crate::search::sort_key;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    /// Texte et échéance, en minutes locales depuis 1970.
    Reminder(String, Option<i64>),
    Countdown(String, i64),
    City(String),
    Timer(u32),
}

const MAX_TEXT: usize = 80;

pub fn parse(text: &str, now: Moment) -> Option<Command> {
    let text = text.trim();
    let (word, rest) = text.split_once(' ')?;
    let rest = rest.trim();
    if rest.is_empty() || rest.chars().count() > MAX_TEXT {
        return None;
    }
    match sort_key(word).as_str() {
        "meteo" => Some(Command::City(rest.into())),
        "rappel" | "rappelle" => {
            let (label, at) = split_time(rest, now);
            (!label.is_empty()).then_some(Command::Reminder(label, at))
        }
        "minuteur" => {
            let word = rest.split(' ').next()?;
            let n = match hour(word) {
                Some(n) => n as u32,
                None => word.trim_end_matches("min").parse().ok()?,
            };
            (1..=600).contains(&n).then_some(Command::Timer(n))
        }
        "rebours" => {
            let words: Vec<&str> = rest.split_whitespace().collect();
            let cut = (1..words.len()).find(|i| date(&words[*i..].join(" "), now).is_some())?;
            let day = date(&words[cut..].join(" "), now)?;
            Some(Command::Countdown(words[..cut].join(" "), day.days()))
        }
        _ => None,
    }
}

/// Retire « demain » et « 18h30 » du texte, où qu'ils soient.
fn split_time(text: &str, now: Moment) -> (String, Option<i64>) {
    let (mut day, mut time, mut label) = (None, None, Vec::new());
    for word in text.split_whitespace() {
        let key = sort_key(word);
        if key == "demain" {
            day = Some(now.days() + 1);
        } else if let Some(t) = hour(&key) {
            time = Some(t);
        } else {
            label.push(word);
        }
    }
    if label.last().is_some_and(|w| *w == "à" || *w == "a") {
        label.pop();
    }
    let at = time.map(|t| {
        let at = day.unwrap_or(now.days()) * 1440 + t;
        // Une heure déjà passée aujourd'hui désigne demain.
        if day.is_none() && at <= now.minutes() {
            at + 1440
        } else {
            at
        }
    });
    (label.join(" "), at.or(day.map(|d| d * 1440 + 9 * 60)))
}

fn hour(word: &str) -> Option<i64> {
    let (h, m) = word.split_once('h').or_else(|| word.split_once(':'))?;
    let h: i64 = h.parse().ok()?;
    let m: i64 = if m.is_empty() { 0 } else { m.parse().ok()? };
    ((0..24).contains(&h) && (0..60).contains(&m)).then_some(h * 60 + m)
}

/// « 12/07 », « 12/07/2027 » ou « 12 juillet ». Sans année : la prochaine fois.
fn date(text: &str, now: Moment) -> Option<Moment> {
    let mut parts = text.split(['/', ' ']).filter(|p| !p.is_empty());
    let day: u32 = parts.next()?.trim_end_matches("er").parse().ok()?;
    let word = parts.next()?;
    let month = match word.parse::<u32>() {
        Ok(m) => m,
        Err(_) => 1 + MONTHS.iter().position(|m| sort_key(m) == sort_key(word))? as u32,
    };
    let year = match parts.next() {
        Some(y) => y.parse().ok()?,
        None if Moment::date(now.year, month, day).days() < now.days() => now.year + 1,
        None => now.year,
    };
    let d = Moment::date(year, month, day);
    (parts.next().is_none() && d.valid()).then_some(d)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn phrases_comprises() {
        let now = Moment {
            hour: 14,
            minute: 30,
            ..Moment::date(2026, 12, 22)
        };
        let at = |d: u32, h: u32, m: u32| {
            Moment {
                hour: h,
                minute: m,
                ..Moment::date(2026, 12, d)
            }
            .minutes()
        };
        let rem = |t: &str, x| Some(Command::Reminder(t.into(), x));
        assert_eq!(
            parse("rappel appeler Lou à 18h30", now),
            rem("appeler Lou", Some(at(22, 18, 30)))
        );
        assert_eq!(
            parse("Rappel pain 9h", now),
            rem("pain", Some(at(23, 9, 0)))
        );
        assert_eq!(
            parse("rappel pain demain", now),
            rem("pain", Some(at(23, 9, 0)))
        );
        assert_eq!(parse("rappel pain", now), rem("pain", None));
        assert_eq!(
            parse("météo Saint-Malo", now),
            Some(Command::City("Saint-Malo".into()))
        );
        let c = |y, m, d| {
            Some(Command::Countdown(
                "Les vacances".into(),
                Moment::date(y, m, d).days(),
            ))
        };
        assert_eq!(
            parse("rebours Les vacances 12 juillet", now),
            c(2027, 7, 12)
        );
        assert_eq!(
            parse("rebours Les vacances 24/12/2026", now),
            c(2026, 12, 24)
        );
        assert_eq!(parse("minuteur 10", now), Some(Command::Timer(10)));
        assert_eq!(parse("minuteur 1h30", now), Some(Command::Timer(90)));
        for bad in [
            "rappel",
            "rebours x 31/02",
            "minuteur 0",
            "brave rappel",
            "rappel 9h",
        ] {
            assert_eq!(parse(bad, now), None, "{bad}");
        }
    }
}
