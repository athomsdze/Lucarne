//! Recherche floue, insensible à la casse et aux accents courants.

fn fold(c: char) -> char {
    let c = c.to_lowercase().next().unwrap_or(c);
    match c {
        'à' | 'â' | 'ä' | 'á' | 'ã' => 'a',
        'é' | 'è' | 'ê' | 'ë' => 'e',
        'î' | 'ï' | 'í' => 'i',
        'ô' | 'ö' | 'ó' | 'õ' => 'o',
        'û' | 'ü' | 'ù' | 'ú' => 'u',
        'ç' => 'c',
        'ñ' => 'n',
        _ => c,
    }
}

/// Clé de tri : ni la casse ni les accents ne comptent.
pub fn sort_key(text: &str) -> String {
    text.chars().map(fold).collect()
}

/// Points d'une lettre : les suites et les débuts de mot comptent plus.
fn points(text: &[char], i: usize, run: u32) -> u32 {
    let word = i == 0 || !text[i - 1].is_alphanumeric();
    1 + run * 2 + if word { 8 } else { 0 } + if i == 0 { 8 } else { 0 }
}

/// Note de correspondance, plus haute si meilleure. `None` si le texte ne correspond pas
/// ou seulement par des lettres éparpillées.
pub fn score(query: &str, text: &str) -> Option<u32> {
    let letters = query.chars().filter(|c| !c.is_whitespace());
    let q: Vec<char> = letters.take(64).map(fold).collect();
    let t: Vec<char> = text.chars().take(256).map(fold).collect();
    if q.is_empty() {
        return None;
    }
    let whole = t
        .windows(q.len())
        .enumerate()
        .filter(|(_, w)| *w == q.as_slice());
    // Un morceau retrouvé tel quel passe avant des lettres dispersées.
    let whole = whole
        .map(|(at, w)| {
            (0..w.len())
                .map(|n| points(&t, at + n, n as u32 + 1))
                .sum::<u32>()
                + 4 * w.len() as u32
        })
        .max();
    let (mut next, mut total, mut run) = (0, 0u32, 0u32);
    for (i, c) in t.iter().enumerate() {
        if q.get(next) == Some(c) {
            next += 1;
            run += 1;
            total += points(&t, i, run);
        } else {
            run = 0;
        }
    }
    let spread = (next == q.len() && total >= 5 * q.len() as u32).then_some(total);
    whole.max(spread)
}

/// Les `limit` meilleurs résultats ; à note égale, le nom le plus court d'abord.
pub fn best<'a>(
    query: &str,
    items: impl Iterator<Item = (&'a str, &'a str)>,
    limit: usize,
) -> Vec<&'a str> {
    let mut hits: Vec<(u32, &str, &str)> = items
        .filter_map(|(id, name)| score(query, name).map(|s| (s, name, id)))
        .collect();
    hits.sort_by(|a, b| {
        b.0.cmp(&a.0)
            .then(a.1.len().cmp(&b.1.len()))
            .then(a.1.cmp(b.1))
    });
    // Les correspondances éparpillées gênent quand il y en a de bien meilleures.
    let floor = hits.first().map_or(0, |h| h.0 / 2);
    hits.retain(|h| h.0 >= floor);
    hits.into_iter().take(limit).map(|h| h.2).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const APPS: [(&str, &str); 5] = [
        ("p", "Paramètres"),
        ("pp", "PowerPoint"),
        ("riot", "Client Riot"),
        ("w", "Word"),
        ("rob", "Roblox Player"),
    ];

    #[test]
    fn accents_casse_et_debut_de_mot() {
        assert_eq!(best("parametres", APPS.into_iter(), 5), ["p"]);
        assert_eq!(best("RIOT", APPS.into_iter(), 5), ["riot"]);
        assert_eq!(best("rp", APPS.into_iter(), 1), ["rob"]);
    }

    #[test]
    fn ecarte_les_correspondances_eparpillees() {
        let apps = [
            ("d", "Discord"),
            ("s", "SOLIDWORKS 2025"),
            ("o", "Sources ODBC"),
        ];
        assert_eq!(best("so", apps.into_iter(), 5), ["o", "s"]);
        assert_eq!(best("dco", apps.into_iter(), 5), ["d"]);
        assert_eq!(score("riot", "Informations système"), None);
        assert!(score("x", "Excel").is_some());
        assert!(score("port", "Pop airport") > score("port", "Pilote ordre test"));
    }

    #[test]
    fn sans_resultat_ou_vide() {
        assert!(best("zzz", APPS.into_iter(), 5).is_empty());
        assert!(best("  ", APPS.into_iter(), 5).is_empty());
        assert!(score(&"a".repeat(100_000), &"a".repeat(100_000)).is_some());
    }
}
