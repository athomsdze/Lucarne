//! Couleur d'accent et contraste.

pub type Rgb = [u8; 3];

/// Couleur de repère par défaut, réservée aux petits signes.
pub const AMBER: Rgb = [232, 166, 92];

fn luminance(c: Rgb) -> f32 {
    let f = |v: u8| {
        let v = f32::from(v) / 255.0;
        if v <= 0.040_45 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * f(c[0]) + 0.7152 * f(c[1]) + 0.0722 * f(c[2])
}

pub fn contrast(a: Rgb, b: Rgb) -> f32 {
    let (x, y) = (luminance(a), luminance(b));
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}

pub fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    std::array::from_fn(|i| {
        (f32::from(a[i]) + (f32::from(b[i]) - f32::from(a[i])) * t).round() as u8
    })
}

/// Rapproche l'accent du blanc ou du noir jusqu'à être lisible sur la surface.
pub fn readable_accent(accent: Rgb, light: bool) -> Rgb {
    let (surface, toward) = if light {
        ([0xEC, 0xEE, 0xF3], [0; 3])
    } else {
        ([0x1A, 0x1D, 0x27], [255; 3])
    };
    let mut c = accent;
    for _ in 0..60 {
        if contrast(c, surface) >= 4.6 {
            break;
        }
        c = mix(c, toward, 0.05);
    }
    c
}

/// Couleur vive à partir d'une teinte en degrés.
pub fn hsl(hue: f32, saturation: f32, lightness: f32) -> Rgb {
    let a = saturation * lightness.min(1.0 - lightness);
    [0.0, 8.0, 4.0].map(|n| {
        let k = (n + hue / 30.0).rem_euclid(12.0);
        ((lightness - a * (k - 3.0).min(9.0 - k).clamp(-1.0, 1.0)) * 255.0).round() as u8
    })
}

/// Deux couleurs vives d'une image : la plus présente, puis une autre teinte.
pub fn dominant(px: &[u32]) -> [Rgb; 2] {
    let mut bins = [[0.0f32; 4]; 18];
    let step = (px.len() / 4000).max(1);
    for p in px.iter().step_by(step) {
        let c = [(p >> 16) as u8, (p >> 8) as u8, *p as u8].map(f32::from);
        let (max, min) = (c[0].max(c[1]).max(c[2]), c[0].min(c[1]).min(c[2]));
        let d = max - min;
        if d < 12.0 {
            continue;
        }
        let hue = if max == c[0] {
            ((c[1] - c[2]) / d).rem_euclid(6.0)
        } else if max == c[1] {
            (c[2] - c[0]) / d + 2.0
        } else {
            (c[0] - c[1]) / d + 4.0
        };
        let weight = (d / max) * d / 255.0;
        let bin = &mut bins[(hue * 3.0) as usize % 18];
        for i in 0..3 {
            bin[i] += c[i] * weight;
        }
        bin[3] += weight;
    }
    let best = |skip: Option<usize>| {
        (0..18usize)
            .filter(|i| skip.is_none_or(|s| i.abs_diff(s).min(18 - i.abs_diff(s)) > 2))
            .max_by(|a, b| bins[*a][3].total_cmp(&bins[*b][3]))
            .filter(|i| bins[*i][3] > 0.0)
    };
    let read = |i: usize| {
        let b = bins[i];
        let c = [b[0], b[1], b[2]].map(|v| v / b[3]);
        // Relève les teintes sombres : elles servent de lueur.
        let lift = (190.0 / c[0].max(c[1]).max(c[2])).max(1.0);
        c.map(|v| (v * lift).min(255.0) as u8)
    };
    match best(None) {
        None => [[201, 206, 216], [126, 134, 149]],
        Some(a) => {
            let first = read(a);
            [
                first,
                best(Some(a)).map_or(mix(first, [255; 3], 0.45), read),
            ]
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accent_toujours_lisible() {
        for c in [
            [0x4A, 0x51, 0xA8],
            [0; 3],
            [255; 3],
            [255, 0, 0],
            [0, 0, 255],
        ] {
            assert!(contrast(readable_accent(c, false), [0x1A, 0x1D, 0x27]) >= 4.6);
            assert!(contrast(readable_accent(c, true), [0xEC, 0xEE, 0xF3]) >= 4.6);
        }
        assert!((contrast([0; 3], [255; 3]) - 21.0).abs() < 0.01);
    }

    #[test]
    fn couleurs_dominantes() {
        let mut px = vec![0xFF40_0808; 300];
        px.extend([0xFF10_30C0; 100]);
        px.extend([0xFF80_8080; 900]);
        let [a, b] = dominant(&px);
        assert!(a[2] > 180 && a[0] < 60 || a[0] > 180 && a[2] < 60);
        assert!(a != b);
        dominant(&[]);
    }

    #[test]
    fn teintes_connues() {
        assert_eq!(hsl(0.0, 1.0, 0.5), [255, 0, 0]);
        assert_eq!(hsl(120.0, 1.0, 0.5), [0, 255, 0]);
        assert_eq!(hsl(240.0, 1.0, 0.5), [0, 0, 255]);
    }
}
