//! Géométrie d'une grille défilante.

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Grid {
    pub columns: usize,
    pub cell: (f32, f32),
    pub count: usize,
    /// Hauteur visible.
    pub view: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Left,
    Right,
    Up,
    Down,
}

impl Grid {
    pub fn max_scroll(&self) -> f32 {
        let rows = self.count.div_ceil(self.columns);
        (rows as f32 * self.cell.1 - self.view).max(0.0)
    }

    /// Coin haut gauche de l'élément, compté depuis le haut de la partie visible.
    pub fn place(&self, i: usize, scroll: f32) -> (f32, f32) {
        let (row, column) = (i / self.columns, i % self.columns);
        (
            column as f32 * self.cell.0,
            row as f32 * self.cell.1 - scroll,
        )
    }

    /// Éléments au moins en partie visibles.
    pub fn visible(&self, scroll: f32) -> std::ops::Range<usize> {
        let first = (scroll.max(0.0) / self.cell.1) as usize * self.columns;
        let last = ((scroll.max(0.0) + self.view) / self.cell.1).ceil() as usize * self.columns;
        first.min(self.count)..last.min(self.count)
    }

    pub fn hit(&self, x: f32, y: f32, scroll: f32) -> Option<usize> {
        if x < 0.0 || y < 0.0 || y >= self.view {
            return None;
        }
        let column = (x / self.cell.0) as usize;
        let i = ((y + scroll) / self.cell.1) as usize * self.columns + column;
        (column < self.columns && i < self.count).then_some(i)
    }

    /// Défilement le plus proche qui montre l'élément en entier.
    pub fn reveal(&self, i: usize, scroll: f32) -> f32 {
        let top = (i / self.columns) as f32 * self.cell.1;
        scroll
            .min(top)
            .max(top + self.cell.1 - self.view)
            .clamp(0.0, self.max_scroll())
    }

    /// Déplacement au clavier ; reste sur place au bord.
    pub fn step(&self, from: Option<usize>, step: Step) -> Option<usize> {
        let last = self.count.checked_sub(1)?;
        let Some(i) = from else { return Some(0) };
        Some(match step {
            Step::Left => i.saturating_sub(1),
            Step::Right => (i + 1).min(last),
            Step::Up => i.checked_sub(self.columns).unwrap_or(i),
            Step::Down if i / self.columns == last / self.columns => i,
            Step::Down => (i + self.columns).min(last),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const G: Grid = Grid {
        columns: 7,
        cell: (200.0, 160.0),
        count: 102,
        view: 640.0,
    };

    #[test]
    fn visibles_et_pointage() {
        assert_eq!(G.max_scroll(), 15.0 * 160.0 - 640.0);
        assert_eq!(G.visible(0.0), 0..28);
        assert_eq!(G.visible(80.0), 0..35);
        assert_eq!(G.visible(G.max_scroll()), 77..102);
        assert_eq!(G.hit(201.0, 161.0, 0.0), Some(8));
        assert_eq!(G.hit(1400.0, 10.0, 0.0), None);
        assert_eq!(G.hit(10.0, 640.0, 0.0), None);
        assert_eq!(G.hit(1300.0, 639.0, G.max_scroll()), None);
        for i in 0..G.count {
            let scroll = G.reveal(i, 0.0);
            let (x, y) = G.place(i, scroll);
            assert_eq!(G.hit(x + 1.0, y + 1.0, scroll), Some(i));
        }
    }

    #[test]
    fn clavier_et_grille_vide() {
        assert_eq!(G.step(None, Step::Down), Some(0));
        assert_eq!(G.step(Some(0), Step::Up), Some(0));
        assert_eq!(G.step(Some(96), Step::Down), Some(101));
        assert_eq!(G.step(Some(101), Step::Down), Some(101));
        assert_eq!(G.step(Some(101), Step::Right), Some(101));
        let empty = Grid { count: 0, ..G };
        assert_eq!(empty.step(None, Step::Left), None);
        assert_eq!((empty.max_scroll(), empty.visible(0.0)), (0.0, 0..0));
    }
}
