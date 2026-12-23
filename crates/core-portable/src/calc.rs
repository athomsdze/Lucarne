//! Calculs et conversions tapés dans la recherche.

const MAX_LENGTH: usize = 200;
const MAX_DEPTH: usize = 24;

/// Résultat prêt à afficher, ou `None` si le texte n'est ni un calcul ni une conversion.
pub fn answer(text: &str) -> Option<String> {
    let text = text.trim();
    if text.len() > MAX_LENGTH {
        return None;
    }
    convert(text).or_else(|| {
        let useful = text.chars().any(|c| "+-*/x×÷^%".contains(c))
            && text.chars().any(|c| c.is_ascii_digit());
        let v = eval(text).filter(|_| useful)?;
        Some(format!("= {}", number(v)))
    })
}

/// Écriture française : virgule, espaces entre les milliers, six décimales au plus.
pub fn number(v: f64) -> String {
    if v.abs() >= 1e15 || (v != 0.0 && v.abs() < 1e-6) {
        return format!("{v:.4e}").replace('.', ",");
    }
    let text = format!("{:.6}", v.abs());
    let (whole, part) = text.split_once('.').unwrap_or((&text, ""));
    let mut out = String::new();
    for (i, c) in whole.chars().enumerate() {
        if i > 0 && (whole.len() - i).is_multiple_of(3) {
            out.push('\u{202F}');
        }
        out.push(c);
    }
    let part = part.trim_end_matches('0');
    if !part.is_empty() {
        out = format!("{out},{part}");
    }
    if v < 0.0 && out != "0" {
        format!("-{out}")
    } else {
        out
    }
}

pub fn eval(text: &str) -> Option<f64> {
    let clean = text.trim_start_matches('=');
    let chars: Vec<char> = clean.chars().filter(|c| !c.is_whitespace()).collect();
    let mut p = Parser {
        chars: &chars,
        depth: 0,
    };
    let v = p.sum()?;
    (p.chars.is_empty() && v.is_finite()).then_some(v)
}

struct Parser<'a> {
    chars: &'a [char],
    depth: usize,
}

impl Parser<'_> {
    fn take(&mut self, set: &str) -> Option<char> {
        let c = *self.chars.first().filter(|c| set.contains(**c))?;
        self.chars = &self.chars[1..];
        Some(c)
    }

    fn sum(&mut self) -> Option<f64> {
        let mut v = self.product()?;
        while let Some(op) = self.take("+-") {
            let b = self.product()?;
            v = if op == '+' { v + b } else { v - b };
        }
        Some(v)
    }

    fn product(&mut self) -> Option<f64> {
        let mut v = self.power()?;
        while let Some(op) = self.take("*x×/÷") {
            let b = self.power()?;
            v = if "/÷".contains(op) { v / b } else { v * b };
        }
        Some(v)
    }

    fn power(&mut self) -> Option<f64> {
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            return None;
        }
        let v = if self.take("-").is_some() {
            -self.power()?
        } else if self.take("+").is_some() {
            self.power()?
        } else {
            let mut base = self.atom()?;
            while self.take("%").is_some() {
                base /= 100.0;
            }
            if self.take("^").is_some() {
                base.powf(self.power()?)
            } else {
                base
            }
        };
        self.depth -= 1;
        Some(v)
    }

    fn atom(&mut self) -> Option<f64> {
        if self.take("(").is_some() {
            let v = self.sum()?;
            self.take(")")?;
            return Some(v);
        }
        let n = self
            .chars
            .iter()
            .take_while(|c| c.is_ascii_digit() || ".,".contains(**c))
            .count();
        let (digits, rest) = self.chars.split_at(n);
        self.chars = rest;
        let text: String = digits
            .iter()
            .map(|c| if *c == ',' { '.' } else { *c })
            .collect();
        text.parse().ok()
    }
}

/// Noms acceptés, famille et valeur dans l'unité de base.
const UNITS: &[(&[&str], u8, f64, &str)] = &[
    (&["mm"], 0, 0.001, "mm"),
    (&["cm"], 0, 0.01, "cm"),
    (&["m", "metre", "metres", "mètre", "mètres"], 0, 1.0, "m"),
    (&["km"], 0, 1000.0, "km"),
    (&["po", "pouce", "pouces", "in"], 0, 0.0254, "pouces"),
    (&["ft", "pied", "pieds"], 0, 0.3048, "pieds"),
    (&["mi", "mile", "miles"], 0, 1609.344, "miles"),
    (&["mg"], 1, 1e-6, "mg"),
    (&["g", "gramme", "grammes"], 1, 0.001, "g"),
    (&["kg", "kilo", "kilos"], 1, 1.0, "kg"),
    (&["t", "tonne", "tonnes"], 1, 1000.0, "t"),
    (&["lb", "livre", "livres"], 1, 0.453_592_37, "livres"),
    (&["oz", "once", "onces"], 1, 0.028_349_523_125, "onces"),
    (&["ml"], 2, 0.001, "ml"),
    (&["cl"], 2, 0.01, "cl"),
    (&["l", "litre", "litres"], 2, 1.0, "l"),
    (&["m3", "m³"], 2, 1000.0, "m³"),
    (&["s", "sec", "seconde", "secondes"], 3, 1.0, "s"),
    (&["min", "minute", "minutes"], 3, 60.0, "min"),
    (&["h", "heure", "heures"], 3, 3600.0, "h"),
    (&["j", "jour", "jours"], 3, 86400.0, "jours"),
    (&["ko", "kb"], 4, 1024.0, "Ko"),
    (&["mo", "mb"], 4, 1_048_576.0, "Mo"),
    (&["go", "gb"], 4, 1_073_741_824.0, "Go"),
    (&["to", "tb"], 4, 1_099_511_627_776.0, "To"),
    (&["km/h", "kmh"], 5, 1.0, "km/h"),
    (&["m/s"], 5, 3.6, "m/s"),
    (&["mph"], 5, 1.609_344, "mph"),
    (&["c", "°c"], 6, 0.0, "°C"),
    (&["f", "°f"], 6, 1.0, "°F"),
];

fn convert(text: &str) -> Option<String> {
    let low = text.to_lowercase();
    let (from, to) = [" en ", " vers ", " in "]
        .iter()
        .find_map(|s| low.split_once(s))?;
    let at = from.find(|c: char| c.is_alphabetic() || c == '°')?;
    let (value, unit) = from.split_at(at);
    let v = eval(value)?;
    let find = |n: &str| UNITS.iter().find(|u| u.0.contains(&n.trim()));
    let (a, b) = (find(unit)?, find(to)?);
    if a.1 != b.1 {
        return None;
    }
    let out = match (a.1, a.2 == b.2, a.2 == 0.0) {
        (6, true, _) => v,
        (6, _, true) => v * 9.0 / 5.0 + 32.0,
        (6, ..) => (v - 32.0) * 5.0 / 9.0,
        _ => v * a.2 / b.2,
    };
    Some(format!("= {} {}", number(out), b.3))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calculs_et_conversions() {
        let f = |t: &str| answer(t).map(|s| s.replace('\u{202F}', " "));
        for (q, r) in [
            ("2+3*4", "= 14"),
            ("(1,5+0.5) x 3", "= 6"),
            ("-2^2", "= -4"),
            ("2^3^2", "= 512"),
            ("20% * 50", "= 10"),
            ("1234567*1", "= 1 234 567"),
            ("10/3", "= 3,333333"),
            ("12 km en m", "= 12 000 m"),
            ("20 c en f", "= 68 °F"),
            ("2 h en min", "= 120 min"),
        ] {
            assert_eq!(f(q).as_deref(), Some(r), "{q}");
        }
    }

    #[test]
    fn entrees_hostiles() {
        let deep = "(".repeat(150);
        let signs = "-".repeat(190) + "1";
        for q in [
            "",
            "2+",
            "1/0",
            "brave",
            "7",
            "5 km en kg",
            "1..2+3",
            deep.as_str(),
            signs.as_str(),
            "9^9^9^9",
        ] {
            assert_eq!(answer(q), None, "{q}");
        }
    }
}
