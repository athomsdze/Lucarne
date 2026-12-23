//! Widgets du bureau : sortes, tailles et rangement sur une grille.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Horloge,
    Mondiales,
    Rebours,
    Meteo,
    Calendrier,
    Rappels,
    Focus,
    Systeme,
    Batteries,
    Lecture,
    Photos,
    Neige,
    Nettoyage,
    Mails,
    Drive,
}

impl Kind {
    pub const ALL: [(Kind, &str); 15] = [
        (Self::Horloge, "Horloge"),
        (Self::Mondiales, "Horloges mondiales"),
        (Self::Rebours, "Compte à rebours"),
        (Self::Meteo, "Météo"),
        (Self::Calendrier, "Calendrier"),
        (Self::Rappels, "Rappels"),
        (Self::Focus, "Focus"),
        (Self::Systeme, "Système"),
        (Self::Batteries, "Batteries"),
        (Self::Lecture, "Lecture en cours"),
        (Self::Photos, "Photos"),
        (Self::Neige, "Boule à neige"),
        (Self::Nettoyage, "Nettoyage du PC"),
        (Self::Mails, "Mails"),
        (Self::Drive, "Drive"),
    ];

    pub fn name(self) -> &'static str {
        Self::ALL.iter().find(|k| k.0 == self).map_or("", |k| k.1)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Size {
    S,
    M,
    L,
}

pub const UNIT: i32 = 168;
pub const GAP: i32 = 16;

impl Size {
    /// Largeur et hauteur, en pixels à 100 %.
    pub fn px(self) -> (i32, i32) {
        let double = UNIT * 2 + GAP;
        match self {
            Self::S => (UNIT, UNIT),
            Self::M => (double, UNIT),
            Self::L => (double, double),
        }
    }
}

/// Position du coin haut gauche, en pixels à 100 %, depuis le haut à droite de l'écran.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Placed {
    pub kind: Kind,
    pub size: Size,
    pub right: i32,
    pub top: i32,
}

impl Placed {
    fn overlaps(&self, o: &Self) -> bool {
        let ((aw, ah), (bw, bh)) = (self.size.px(), o.size.px());
        self.right < o.right + bw
            && o.right < self.right + aw
            && self.top < o.top + bh
            && o.top < self.top + ah
    }
}

/// Disposition de départ, celle de la maquette.
pub fn default_layout() -> Vec<Placed> {
    use Kind::*;
    use Size::*;
    let mut all = Vec::new();
    for (kind, size) in [
        (Horloge, S),
        (Meteo, S),
        (Lecture, M),
        (Calendrier, S),
        (Systeme, S),
        (Focus, M),
        (Nettoyage, M),
    ] {
        let p = free_spot(&all, kind, size, (1920, 1080));
        all.push(p);
    }
    all
}

/// Première place libre, de haut en bas puis de droite à gauche.
pub fn free_spot(all: &[Placed], kind: Kind, size: Size, area: (i32, i32)) -> Placed {
    let step = UNIT + GAP;
    let (w, h) = size.px();
    let mut first = Placed {
        kind,
        size,
        right: 30,
        top: 24,
    };
    let start = first;
    // Colonnes par deux : un petit widget remplit d'abord la ligne à gauche de son voisin.
    for pair in 0..(area.0 / (2 * step)).max(1) {
        for row in 0..((area.1 - 24 - h) / step + 1).max(1) {
            for column in (0..2).rev() {
                let right = 30 + (pair * 2 + column) * step;
                if w > UNIT && column == 1 || right + w > area.0 {
                    continue;
                }
                (first.right, first.top) = (right, 24 + row * step);
                if all.iter().all(|o| !o.overlaps(&first)) {
                    return first;
                }
            }
        }
    }
    start
}

/// Aimante la position `at` du widget `i` aux bords de ses voisins et de l'écran.
pub fn snap(all: &[Placed], i: usize, at: (i32, i32), area: (i32, i32)) -> (i32, i32) {
    const NEAR: i32 = 12;
    let (w, h) = all[i].size.px();
    let mut xs = vec![30, area.0 - w - 30];
    let mut ys = vec![24, area.1 - h - 24];
    for (j, o) in all.iter().enumerate() {
        if j != i {
            let (ow, oh) = o.size.px();
            xs.extend([
                o.right,
                o.right + ow + GAP,
                o.right - w - GAP,
                o.right + ow - w,
            ]);
            ys.extend([o.top, o.top + oh + GAP, o.top - h - GAP, o.top + oh - h]);
        }
    }
    let pull = |v: i32, near: &[i32]| {
        near.iter()
            .copied()
            .min_by_key(|n| (n - v).abs())
            .filter(|n| (n - v).abs() <= NEAR)
            .unwrap_or(v)
    };
    (
        pull(at.0, &xs).clamp(0, (area.0 - w).max(0)),
        pull(at.1, &ys).clamp(0, (area.1 - h).max(0)),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disposition_sans_chevauchement() {
        let mut all = default_layout();
        let apart = |all: &[Placed]| {
            (0..all.len()).all(|i| (i + 1..all.len()).all(|j| !all[i].overlaps(&all[j])))
        };
        assert_eq!((all[0].right, all[1].right, all[2].top), (214, 30, 208));
        for (kind, _) in Kind::ALL {
            all.push(free_spot(&all, kind, Size::M, (1920, 1040)));
        }
        assert!(apart(&all));
        assert_eq!(snap(&all, 0, (35, 19), (1920, 1040)), (30, 24));
        assert_eq!(snap(&all, 0, (-500, 9999), (1920, 1040)), (0, 872));
    }
}
