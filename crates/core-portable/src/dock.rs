//! Grossissement, placement et ordre des icônes du dock.

/// Nombre maximal d'entrées épinglées.
pub const MAX_PINS: usize = 128;

/// Échelle d'une icône à la distance `distance` du curseur.
/// Vaut `max` sous le curseur, puis redescend en cosinus jusqu'à 1 à la portée `reach`.
pub fn magnify(distance: f32, reach: f32, max: f32) -> f32 {
    let d = distance.abs();
    if !d.is_finite() || !reach.is_finite() || reach <= 0.0 || max <= 1.0 || d >= reach {
        return 1.0;
    }
    1.0 + (max - 1.0) * (1.0 + (std::f32::consts::PI * d / reach).cos()) / 2.0
}

/// Élément du dock : largeur au repos, et s'il grossit sous le curseur.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Slot {
    pub width: f32,
    pub zooms: bool,
}

pub struct Zoom {
    pub max: f32,
    pub reach: f32,
    /// Position du curseur, 0 étant le centre du dock.
    pub cursor: f32,
    /// Avancement du grossissement, de 0 (repos) à 1.
    pub amount: f32,
}

/// Place les éléments autour du centre 0 et renvoie la longueur totale.
/// `out` reçoit `(début, taille)` ; il est réutilisé pour ne rien allouer à chaque image.
/// Les distances sont prises sur les positions au repos, ce qui évite tout tremblement.
pub fn layout(slots: &[Slot], gap: f32, zoom: &Zoom, out: &mut Vec<(f32, f32)>) -> f32 {
    out.clear();
    let total = |sizes: &mut dyn Iterator<Item = f32>| sizes.map(|w| w + gap).sum::<f32>() - gap;
    if slots.is_empty() {
        return 0.0;
    }
    let mut rest = -total(&mut slots.iter().map(|s| s.width)) / 2.0;
    for s in slots {
        let center = rest + s.width / 2.0;
        let grow = magnify(zoom.cursor - center, zoom.reach, zoom.max) - 1.0;
        let scale = if s.zooms {
            1.0 + grow * zoom.amount
        } else {
            1.0
        };
        out.push((0.0, s.width * scale));
        rest += s.width + gap;
    }
    let length = total(&mut out.iter().map(|o| o.1));
    let mut x = -length / 2.0;
    for o in out.iter_mut() {
        o.0 = x;
        x += o.1 + gap;
    }
    length
}

/// Applications épinglées, dans l'ordre d'affichage, repérées par leur identité.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Pins(Vec<String>);

impl Pins {
    pub fn new(ids: impl IntoIterator<Item = String>) -> Self {
        let mut pins = Self::default();
        for id in ids {
            pins.insert(&id, usize::MAX);
        }
        pins
    }

    pub fn ids(&self) -> &[String] {
        &self.0
    }

    /// Épingle à la position voulue. Refuse les doublons et le dépassement du plafond.
    pub fn insert(&mut self, id: &str, at: usize) -> bool {
        if id.is_empty() || self.0.len() >= MAX_PINS || self.0.iter().any(|x| x == id) {
            return false;
        }
        self.0.insert(at.min(self.0.len()), id.to_owned());
        true
    }

    pub fn remove(&mut self, id: &str) -> bool {
        let before = self.0.len();
        self.0.retain(|x| x != id);
        self.0.len() != before
    }

    /// Déplace une icône ; `to` est sa position finale.
    pub fn move_to(&mut self, id: &str, to: usize) -> bool {
        let Some(from) = self.0.iter().position(|x| x == id) else {
            return false;
        };
        let item = self.0.remove(from);
        self.0.insert(to.min(self.0.len()), item);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn courbe_continue_et_bornee() {
        assert_eq!(magnify(0.0, 100.0, 1.6), 1.6);
        assert_eq!(magnify(100.0, 100.0, 1.6), 1.0);
        assert!((magnify(99.99, 100.0, 1.6) - 1.0).abs() < 1e-3);
        assert_eq!(magnify(-30.0, 100.0, 1.6), magnify(30.0, 100.0, 1.6));
        let mut last = 1.6;
        for d in 1..=100 {
            let s = magnify(d as f32, 100.0, 1.6);
            assert!(s <= last && s >= 1.0);
            last = s;
        }
    }

    #[test]
    fn valeurs_absurdes_sans_effet() {
        for (d, r, m) in [
            (f32::NAN, 10.0, 2.0),
            (0.0, 0.0, 2.0),
            (0.0, f32::NAN, 2.0),
            (0.0, 10.0, 0.5),
        ] {
            assert_eq!(magnify(d, r, m), 1.0);
        }
    }

    #[test]
    fn placement_sans_chevauchement() {
        let mut out = Vec::new();
        let icon = Slot {
            width: 54.0,
            zooms: true,
        };
        let mut zoom = Zoom {
            max: 1.6,
            reach: 166.0,
            cursor: 0.0,
            amount: 0.0,
        };
        assert_eq!(layout(&[], 10.0, &zoom, &mut out), 0.0);
        assert_eq!(layout(&[icon; 3], 10.0, &zoom, &mut out), 182.0);
        assert_eq!(out[1], (-27.0, 54.0));
        zoom.amount = 1.0;
        let clock = Slot {
            width: 112.0,
            zooms: false,
        };
        let wide = layout(&[icon, icon, icon, clock], 10.0, &zoom, &mut out);
        assert!(wide > 304.0);
        assert_eq!(out[3].1, 112.0);
        for pair in out.windows(2) {
            assert!((pair[0].0 + pair[0].1 + 10.0 - pair[1].0).abs() < 1e-3);
        }
        assert!((out[0].0 + wide / 2.0).abs() < 1e-3);
    }

    #[test]
    fn ordre_des_epingles() {
        let mut p = Pins::new(["a", "b", "c", "a"].map(String::from));
        assert_eq!(p.ids(), ["a", "b", "c"]);
        assert!(p.move_to("a", 2));
        assert_eq!(p.ids(), ["b", "c", "a"]);
        assert!(p.insert("riot", 1) && !p.insert("riot", 0) && !p.insert("", 0));
        assert_eq!(p.ids(), ["b", "riot", "c", "a"]);
        assert!(p.remove("c") && !p.remove("c") && !p.move_to("c", 0));
        for i in 0..200 {
            p.insert(&format!("x{i}"), 0);
        }
        assert_eq!(p.ids().len(), MAX_PINS);
    }
}
