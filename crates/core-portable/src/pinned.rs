//! Applications épinglées à la barre de Windows : ordre, et report des changements dans le dock.

/// Place d'un nom dans la liste brute de Windows, qui contient du texte UTF-16.
pub fn position(raw: &[u8], name: &str) -> Option<usize> {
    let wanted: Vec<u8> = name.encode_utf16().flat_map(u16::to_le_bytes).collect();
    if wanted.is_empty() {
        return None;
    }
    raw.windows(wanted.len()).position(|w| w == wanted)
}

/// `seen` : ce que Windows montrait la dernière fois. Un dock jamais accordé, ou resté
/// identique, prend la liste telle quelle ; sinon seuls les ajouts et retraits sont reportés.
pub fn follow(pins: &[String], seen: &[String], now: &[String]) -> Vec<String> {
    if seen.is_empty() || pins == seen {
        return now.to_vec();
    }
    let gone = |id: &String| seen.contains(id) && !now.contains(id);
    let mut out: Vec<String> = pins.iter().filter(|id| !gone(id)).cloned().collect();
    for id in now {
        if !seen.contains(id) && !out.contains(id) {
            out.push(id.clone());
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ordre_lu_a_une_adresse_impaire() {
        let mut raw = vec![7u8];
        for t in ["Brave.lnk", "File Explorer.lnk"] {
            raw.extend(t.encode_utf16().flat_map(u16::to_le_bytes));
            raw.extend([0, 0]);
        }
        let (a, b) = (
            position(&raw, "Brave.lnk"),
            position(&raw, "File Explorer.lnk"),
        );
        assert!(a == Some(1) && b > a);
        assert_eq!(
            (position(&raw, "Discord.lnk"), position(&raw, "")),
            (None, None)
        );
    }

    #[test]
    fn report_des_changements() {
        let v = |t: &str| t.split_whitespace().map(String::from).collect::<Vec<_>>();
        assert_eq!(follow(&v("x y"), &[], &v("a b")), v("a b"));
        assert_eq!(follow(&v("a b"), &v("a b"), &v("b c a")), v("b c a"));
        // Steam ajouté à la main reste ; `a` est retiré, `c` arrive.
        assert_eq!(
            follow(&v("b steam a"), &v("a b"), &v("b c")),
            v("b steam c")
        );
        // Retirée du dock à la main : elle ne revient pas toute seule.
        assert_eq!(follow(&v("a"), &v("a b"), &v("a b c")), v("a c"));
    }
}
