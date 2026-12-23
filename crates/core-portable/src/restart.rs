//! Règle de relance : 3 relances au plus par période glissante de 10 minutes.

use std::time::Duration;

pub const MAX_RESTARTS: usize = 3;
pub const WINDOW: Duration = Duration::from_secs(600);

#[derive(Debug, Default)]
pub struct RestartPolicy {
    recent: [Option<Duration>; MAX_RESTARTS],
}

impl RestartPolicy {
    /// `now` est une horloge qui ne recule jamais. Renvoie `true` et note la relance si permise.
    pub fn allow(&mut self, now: Duration) -> bool {
        for slot in &mut self.recent {
            if slot.is_none_or(|t| now.saturating_sub(t) >= WINDOW) {
                *slot = Some(now);
                return true;
            }
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trois_puis_arret_puis_reprise() {
        let mut p = RestartPolicy::default();
        let s = Duration::from_secs;
        assert!(p.allow(s(0)) && p.allow(s(20)) && p.allow(s(40)));
        assert!(!p.allow(s(60)) && !p.allow(s(599)));
        assert!(p.allow(s(600)));
        assert!(!p.allow(s(610)));
        assert!(p.allow(s(620)));
    }
}
