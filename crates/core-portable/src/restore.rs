//! Mémorise l'état de Windows avant de le modifier, puis le rétablit.
//!
//! Le fichier marqueur existe si et seulement si Windows est, ou a pu être, modifié.

use crate::files::{read_limited, write_atomic};
use serde::{Deserialize, Serialize};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

pub const SCHEMA_VERSION: u32 = 1;
const MAX_BYTES: u64 = 64 * 1024;
/// Barre des tâches toujours visible : repli si l'état d'origine est illisible.
const TASKBAR_VISIBLE: u32 = 0;
/// Seuls bits définis par Windows : masquage automatique et premier plan.
const TASKBAR_MASK: u32 = 0b11;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Marker {
    pub schema_version: u32,
    pub taskbar_state: u32,
}

/// Ce que la restauration sait lire et régler ; remplacé par un faux dans les tests.
pub trait Desktop {
    fn taskbar_state(&self) -> u32;
    fn set_taskbar_state(&self, state: u32);
    /// Remet la fenêtre de la barre à l'écran. `false` : elle est introuvable ou reste cachée.
    fn show_taskbar(&self) -> bool;
}

#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    /// Aucun marqueur : rien n'avait été modifié.
    Nothing,
    Restored,
    /// Marqueur illisible : barre remise visible, fichier gardé à côté.
    Fallback,
}

pub fn marker_path(state_dir: &Path) -> PathBuf {
    state_dir.join("restore.json")
}

/// À appeler avant toute modification. Un marqueur déjà présent vient d'un arrêt brutal :
/// l'état d'origine est alors rétabli d'abord, pour ne jamais mémoriser un état modifié.
pub fn remember(desktop: &impl Desktop, state_dir: &Path) -> io::Result<()> {
    restore(desktop, state_dir)?;
    let marker = Marker {
        schema_version: SCHEMA_VERSION,
        taskbar_state: desktop.taskbar_state() & TASKBAR_MASK,
    };
    write_atomic(&marker_path(state_dir), &serde_json::to_vec(&marker)?)
}

/// Rétablit l'état d'origine. Peut être appelée plusieurs fois sans risque.
/// Le marqueur n'est retiré qu'après avoir relu l'état rétabli.
pub fn restore(desktop: &impl Desktop, state_dir: &Path) -> io::Result<Outcome> {
    let path = marker_path(state_dir);
    let parsed = match read_limited(&path, MAX_BYTES) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Outcome::Nothing),
        Err(_) => None,
        Ok(bytes) => serde_json::from_slice::<Marker>(&bytes)
            .ok()
            .filter(|m| m.schema_version == SCHEMA_VERSION && m.taskbar_state <= TASKBAR_MASK),
    };
    let wanted = parsed.as_ref().map_or(TASKBAR_VISIBLE, |m| m.taskbar_state);
    let shown = desktop.show_taskbar();
    desktop.set_taskbar_state(wanted);
    if !shown || desktop.taskbar_state() & TASKBAR_MASK != wanted {
        return Err(io::Error::other(
            "la barre des tâches n'a pas repris son état",
        ));
    }
    if parsed.is_some() {
        fs::remove_file(&path)?;
        Ok(Outcome::Restored)
    } else {
        fs::rename(&path, path.with_extension("illisible"))?;
        Ok(Outcome::Fallback)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::files::temp_dir;
    use std::cell::Cell;

    struct Fake {
        state: Cell<u32>,
        hidden: Cell<bool>,
        stuck: bool,
    }

    impl Desktop for Fake {
        fn taskbar_state(&self) -> u32 {
            self.state.get()
        }
        fn set_taskbar_state(&self, state: u32) {
            if !self.stuck {
                self.state.set(state);
            }
        }
        fn show_taskbar(&self) -> bool {
            self.hidden.set(self.stuck);
            !self.stuck
        }
    }

    fn fake(state: u32) -> Fake {
        Fake {
            state: Cell::new(state),
            hidden: Cell::new(false),
            stuck: false,
        }
    }

    #[test]
    fn aller_retour_pour_chaque_etat_d_origine() {
        for origin in 0..=TASKBAR_MASK {
            let dir = temp_dir(&format!("restore-{origin}"));
            let d = fake(origin);
            remember(&d, &dir).unwrap();
            d.set_taskbar_state(1);
            d.hidden.set(true);
            assert_eq!(restore(&d, &dir).unwrap(), Outcome::Restored);
            assert_eq!((d.taskbar_state(), d.hidden.get()), (origin, false));
            assert_eq!(restore(&d, &dir).unwrap(), Outcome::Nothing);
            fs::remove_dir_all(dir).unwrap();
        }
    }

    #[test]
    fn plantage_puis_relance_garde_le_vrai_etat() {
        let dir = temp_dir("crash");
        let d = fake(0);
        remember(&d, &dir).unwrap();
        d.set_taskbar_state(1);
        remember(&d, &dir).unwrap();
        d.set_taskbar_state(1);
        restore(&d, &dir).unwrap();
        assert_eq!(d.taskbar_state(), 0);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn marqueur_illisible_remet_la_barre() {
        let bad: [&[u8]; 5] = [
            b"",
            b"{",
            br#"{"schema_version":9,"taskbar_state":1}"#,
            br#"{"schema_version":1,"taskbar_state":99}"#,
            br#"{"schema_version":1,"taskbar_state":1,"x":0}"#,
        ];
        for bytes in bad {
            let dir = temp_dir("bad");
            fs::write(marker_path(&dir), bytes).unwrap();
            let d = fake(1);
            assert_eq!(restore(&d, &dir).unwrap(), Outcome::Fallback);
            assert_eq!(d.taskbar_state(), 0);
            assert_eq!(restore(&d, &dir).unwrap(), Outcome::Nothing);
            fs::remove_dir_all(dir).unwrap();
        }
    }

    #[test]
    fn echec_garde_le_marqueur_pour_reessayer() {
        let dir = temp_dir("stuck");
        let mut d = fake(0);
        remember(&d, &dir).unwrap();
        d.state.set(1);
        d.stuck = true;
        assert!(restore(&d, &dir).is_err());
        assert!(marker_path(&dir).exists());
        d.stuck = false;
        assert_eq!(restore(&d, &dir).unwrap(), Outcome::Restored);
        fs::remove_dir_all(dir).unwrap();
    }
}
