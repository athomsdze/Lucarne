//! Temps d'une lecture, retrouvé dans le texte affiché par une fenêtre.

use crate::paint::Image;

/// Morceau `[gauche, haut, droite, bas]`, ramené dans l'image.
pub fn cut(m: &Image, [x0, y0, x1, y1]: [usize; 4]) -> Image {
    let (x1, y1) = (x1.min(m.w), y1.min(m.h));
    let (x0, y0) = (x0.min(x1), y0.min(y1));
    let mut out = Image::new(x1 - x0, y1 - y0);
    if out.w > 0 {
        for (i, line) in out.px.chunks_exact_mut(x1 - x0).enumerate() {
            line.copy_from_slice(&m.px[(y0 + i) * m.w + x0..][..x1 - x0]);
        }
    }
    out
}

/// Ne garde que ce qui est presque blanc, en noir sur blanc : un texte posé sur une vidéo.
pub fn bright(m: &Image) -> Image {
    let mut out = Image::new(m.w, m.h);
    for (to, p) in out.px.iter_mut().zip(&m.px) {
        let low = (p & 0xFF).min(p >> 8 & 0xFF).min(p >> 16 & 0xFF);
        // De 150 (blanc) à 230 (noir) : les bords du texte restent doux.
        let v = 255 - (low.clamp(150, 230) - 150) * 255 / 80;
        *to = 0xFF00_0000 | (v * 0x01_0101);
    }
    out
}

/// Agrandit `n` fois, en douceur : un petit texte devient lisible.
pub fn grow(m: &Image, n: usize) -> Image {
    let mut out = Image::new(m.w * n, m.h * n);
    if m.w < 2 || m.h < 2 {
        return out;
    }
    let n = n as f32;
    let wide = out.w;
    for (i, p) in out.px.iter_mut().enumerate() {
        let u = ((i % wide) as f32 + 0.5) / n - 0.5;
        let v = ((i / wide) as f32 + 0.5) / n - 0.5;
        let (u, v) = (
            u.clamp(0.0, m.w as f32 - 1.01),
            v.clamp(0.0, m.h as f32 - 1.01),
        );
        *p = m.soft(u, v, 1.0);
    }
    out
}

/// « 9:37 / 17:54 » dans un texte lu à l'écran : position et durée, en secondes.
pub fn times(text: &str) -> Option<(f64, f64)> {
    let mut last: Option<(f64, usize)> = None;
    let bytes = text.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if !bytes[i].is_ascii_digit() {
            i += 1;
            continue;
        }
        let from = i;
        while i < bytes.len() && (bytes[i].is_ascii_digit() || bytes[i] == b':') {
            i += 1;
        }
        let Some(now) = seconds(&text[from..i]) else {
            continue;
        };
        if let Some((before, end)) = last {
            let between = text[end..from].trim();
            if ["", "/", "|", "I", "l", "\\"].contains(&between) && before <= now && now >= 1.0 {
                return Some((before, now));
            }
        }
        last = Some((now, i));
    }
    None
}

/// « 17:54 » ou « 1:02:03 ».
pub fn seconds(t: &str) -> Option<f64> {
    let parts: Vec<&str> = t.split(':').collect();
    if !(2..=3).contains(&parts.len()) || !(1..=2).contains(&parts[0].len()) {
        return None;
    }
    let mut all = parts[0].parse::<u32>().ok()?;
    for p in &parts[1..] {
        let v: u32 = p.parse().ok()?;
        if p.len() != 2 || v > 59 {
            return None;
        }
        all = all * 60 + v;
    }
    Some(f64::from(all))
}

/// Le texte lu à l'écran contient-il ce titre ? La lecture se trompe parfois d'une lettre :
/// la moitié des mots suffit.
pub fn mentions(text: &str, title: &str) -> bool {
    let text = crate::search::sort_key(text);
    let title = crate::search::sort_key(title);
    let words: Vec<&str> = title
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.chars().count() > 3)
        .collect();
    let seen = words.iter().filter(|w| text.contains(**w)).count();
    !words.is_empty() && seen * 2 >= words.len()
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lit_le_temps() {
        assert_eq!(times("Dl 9:37 / 17:54 • Un"), Some((577.0, 1074.0)));
        assert_eq!(times("1:02:03/2:00:00"), Some((3723.0, 7200.0)));
        assert_eq!(times("13:50"), None);
        assert_eq!(times("17:54 / 9:37"), None);
        assert_eq!(times("13:50 vues 27:36"), None);
        assert_eq!(times("9:99 / 17:54"), None);
        assert!(mentions(
            "Yai testé les optimisations PC",
            "J'ai testé les optimisations"
        ));
        assert!(!mentions(
            "Accueil Abonnements",
            "J'ai testé les optimisations"
        ));
        assert!(!mentions("tout", ""));
    }

    #[test]
    fn isole_le_texte_clair() {
        let mut m = Image::new(3, 1);
        m.px = vec![0xFF_FF_FF_FF, 0xFF_40_80_FF, 0xFF_00_00_00];
        assert_eq!(bright(&m).px, [0xFF_00_00_00, 0xFF_FF_FF_FF, 0xFF_FF_FF_FF]);
    }
}
