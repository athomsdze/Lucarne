//! Lecture prudente d'un calendrier `.ics` local : titre et début des événements.

use crate::date::Moment;

const MAX_EVENTS: usize = 2000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Event {
    pub start: Moment,
    /// Sans heure : toute la journée.
    pub all_day: bool,
    pub title: String,
}

/// `to_local` convertit une heure universelle. Les répétitions ne sont pas développées.
pub fn parse(text: &str, to_local: impl Fn(Moment) -> Moment) -> Vec<Event> {
    let mut out = Vec::new();
    let mut current: Option<(Option<(Moment, bool)>, String)> = None;
    // Une ligne qui commence par un blanc prolonge la précédente.
    let text = text
        .replace("\r\n", "\n")
        .replace("\n ", "")
        .replace("\n\t", "");
    for line in text.lines() {
        let Some((name, value)) = line.split_once(':') else {
            continue;
        };
        let key = name.split(';').next().unwrap_or_default();
        match (key, value) {
            ("BEGIN", "VEVENT") => current = Some((None, String::new())),
            ("END", "VEVENT") => {
                if let Some((Some((start, all_day)), title)) = current.take()
                    && out.len() < MAX_EVENTS
                {
                    out.push(Event {
                        start,
                        all_day,
                        title,
                    });
                }
            }
            ("DTSTART", v) => {
                if let Some(e) = &mut current {
                    e.0 = date(v)
                        .map(|(m, day)| (if v.ends_with('Z') { to_local(m) } else { m }, day));
                }
            }
            ("SUMMARY", v) => {
                if let Some(e) = &mut current {
                    let clean = v
                        .replace("\\,", ",")
                        .replace("\\;", ";")
                        .replace("\\n", " ");
                    e.1 = clean.chars().filter(|c| !c.is_control()).take(80).collect();
                }
            }
            _ => {}
        }
    }
    out.sort_by_key(|e| e.start);
    out
}

fn date(v: &str) -> Option<(Moment, bool)> {
    let n = |r: std::ops::Range<usize>| v.get(r)?.parse::<u32>().ok();
    let mut m = Moment::date(n(0..4)? as i32, n(4..6)?, n(6..8)?);
    let all_day = v.len() == 8;
    if !all_day {
        (m.hour, m.minute) = (n(9..11)?, n(11..13)?);
    }
    m.valid().then_some((m, all_day))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calendrier_normal_et_abime() {
        let text = "BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nDTSTART;TZID=Europe/Paris:20261223T093000\r\nSUMMARY:Point\\, long\r\n  titre\r\nEND:VEVENT\r\nBEGIN:VEVENT\r\nDTSTART;VALUE=DATE:20261222\r\nSUMMARY:Congé\r\nEND:VEVENT\r\nBEGIN:VEVENT\r\nDTSTART:20261299T000000\r\nEND:VEVENT\r\n";
        let e = parse(text, |m| m);
        assert_eq!(e.len(), 2);
        assert!(e[0].all_day && e[0].title == "Congé");
        assert_eq!(
            (e[1].start.hour, e[1].title.as_str()),
            (9, "Point, long titre")
        );
        for bad in [
            "",
            ":::",
            "BEGIN:VEVENT\nDTSTART:é\nEND:VEVENT",
            "END:VEVENT",
        ] {
            assert!(parse(bad, |m| m).is_empty());
        }
    }
}
