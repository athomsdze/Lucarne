//! Annonce d'une nouvelle version : lecture, comparaison et texte signé.

use serde::Deserialize;

/// Fichier `mise-a-jour.json`, posé à côté de l'installateur.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Notice {
    pub version: String,
    /// Empreinte SHA-256 de l'installateur, en hexadécimal.
    pub sha256: String,
    /// Signature ECDSA P-256 de `signed`, en hexadécimal.
    pub signature: String,
}

impl Notice {
    pub fn parse(bytes: &[u8]) -> Option<Self> {
        serde_json::from_slice(bytes).ok()
    }

    /// La version fait partie du texte signé : une ancienne annonce ne peut pas être maquillée.
    pub fn signed(&self) -> String {
        format!("Lucarne\n{}\n{}", self.version, self.sha256)
    }
}

fn numbers(version: &str) -> Option<[u32; 3]> {
    let all: Option<Vec<u32>> = version.split('.').map(|n| n.parse().ok()).collect();
    all?.try_into().ok()
}

/// Une version illisible n'est jamais plus récente.
pub fn newer(version: &str, than: &str) -> bool {
    match (numbers(version), numbers(than)) {
        (Some(a), Some(b)) => a > b,
        _ => false,
    }
}

pub fn from_hex<const N: usize>(text: &str) -> Option<[u8; N]> {
    let text = text.trim().as_bytes();
    if text.len() != N * 2 {
        return None;
    }
    let digit = |c: u8| char::from(c).to_digit(16);
    let mut out = [0; N];
    for (o, pair) in out.iter_mut().zip(text.as_chunks::<2>().0) {
        *o = (digit(pair[0])? * 16 + digit(pair[1])?) as u8;
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions() {
        assert!(newer("1.0.10", "1.0.9"));
        assert!(newer("2.0.0", "1.9.9"));
        for v in ["1.0.0", "0.9.9", "1.0", "1.0.x", "", "1.0.0.1"] {
            assert!(!newer(v, "1.0.0"), "{v}");
        }
    }

    #[test]
    fn annonce() {
        let n = Notice::parse(br#"{"version":"1.2.3","sha256":"ab","signature":"cd"}"#).unwrap();
        assert_eq!(n.signed(), "Lucarne\n1.2.3\nab");
        assert_eq!(Notice::parse(br#"{"version":"1.2.3"}"#), None);
        assert_eq!(from_hex::<2>("0aFf"), Some([10, 255]));
        assert_eq!(from_hex::<2>("0aFg"), None);
        assert_eq!(from_hex::<2>("0aF"), None);
    }
}
