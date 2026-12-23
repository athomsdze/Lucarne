//! Échanges entre la page des fenêtres Mails et Drive et le programme.
//!
//! La page ne reçoit jamais de clé d'accès : elle demande, et le programme vérifie avant d'agir.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Service {
    Mail,
    Drive,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(tag = "op", rename_all = "lowercase")]
pub enum Order {
    /// La page est prête.
    Hello {
        id: u32,
    },
    Api {
        id: u32,
        account: String,
        host: Service,
        method: String,
        path: String,
        /// Le corps est un mail complet et non du JSON.
        #[serde(default)]
        mail: bool,
        #[serde(default)]
        body: Option<String>,
    },
    /// Contenu d'un fichier, pour un aperçu.
    Data {
        id: u32,
        account: String,
        path: String,
    },
    /// Fichiers lâchés ou choisis dans la page ; leurs chemins arrivent à part.
    Dropped {
        id: u32,
    },
    Upload {
        id: u32,
        account: String,
        parent: String,
        files: Vec<String>,
    },
    Download {
        id: u32,
        account: String,
        path: String,
        name: String,
        /// Pièce jointe d'un mail, que Google envoie sous forme de texte.
        #[serde(default)]
        attachment: bool,
    },
    Cancel {
        id: u32,
    },
    /// Ouvre un fichier téléchargé par cette fenêtre.
    Open {
        path: String,
    },
    Reveal {
        path: String,
    },
    Browse {
        url: String,
    },
    Connect {
        id: u32,
        #[serde(default)]
        account: String,
    },
    /// Les widgets doivent se mettre à jour.
    Changed,
    Close,
}

impl Order {
    pub fn read(text: &str) -> Option<Self> {
        serde_json::from_str(text).ok()
    }
}

/// Réponse à une demande. `status` suit les codes du web ; 0 : pas de réseau.
#[derive(Serialize)]
struct Answer<'a> {
    id: u32,
    status: u32,
    body: &'a str,
}

pub fn answer(id: u32, status: u32, body: &str) -> String {
    serde_json::to_string(&Answer { id, status, body }).unwrap_or_default()
}

pub fn progress(id: u32, done: u64, total: u64) -> String {
    format!(r#"{{"event":"progress","id":{id},"done":{done},"total":{total}}}"#)
}

/// Le programme a refermé la fenêtre : la page finit ses envois puis répond « close ».
pub const CLOSING: &str = r#"{"event":"closing"}"#;

/// Ce que la fenêtre doit montrer en s'ouvrant.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Target {
    #[serde(default)]
    pub account: String,
    /// Conversation ou fichier à montrer.
    #[serde(default)]
    pub item: String,
    /// Fichiers lâchés sur le widget.
    #[serde(default)]
    pub files: Vec<Given>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Given {
    pub path: String,
    pub name: String,
    pub size: u64,
    pub folder: bool,
}

impl Target {
    pub fn write(&self) -> String {
        serde_json::to_string(self).unwrap_or_default()
    }

    pub fn read(text: &str) -> Option<Self> {
        serde_json::from_str(text).ok()
    }

    /// Annonce envoyée à une fenêtre déjà ouverte.
    pub fn event(&self) -> String {
        format!(r#"{{"event":"open","target":{}}}"#, self.write())
    }
}

pub fn list(all: &[String]) -> String {
    serde_json::to_string(all).unwrap_or_default()
}

pub fn given(all: &[Given]) -> String {
    serde_json::to_string(all).unwrap_or_default()
}

/// Premier message : comptes, page à montrer et couleurs.
pub fn hello(
    mode: &str,
    accounts: &[String],
    target: &Target,
    light: bool,
    accent: &str,
) -> String {
    #[derive(Serialize)]
    struct Hello<'a> {
        mode: &'a str,
        accounts: &'a [String],
        target: &'a Target,
        light: bool,
        accent: &'a str,
    }
    let h = Hello {
        mode,
        accounts,
        target,
        light,
        accent,
    };
    serde_json::to_string(&h).unwrap_or_default()
}

/// Liste fermée de ce que la page peut demander à Google. Effacer pour toujours, changer les
/// réglages de la boîte ou partager un fichier n'en font pas partie.
pub fn allowed(host: Service, method: &str, path: &str) -> bool {
    let clean = path
        .bytes()
        .all(|b| b.is_ascii_graphic() && b != b'#' && b != b'\\');
    let route = path.split('?').next().unwrap_or("");
    let mut parts = route.split('/');
    let banned = [
        "..",
        "batchDelete",
        "settings",
        "permissions",
        "watch",
        "stop",
    ];
    if !clean || parts.any(|p| banned.contains(&p) || p.contains('%')) {
        return false;
    }
    let inside = |roots: &[&str]| roots.iter().any(|r| route.starts_with(r));
    let known = match host {
        Service::Mail => inside(&[
            "/gmail/v1/users/me/threads",
            "/gmail/v1/users/me/messages",
            "/gmail/v1/users/me/labels",
            "/gmail/v1/users/me/drafts",
            "/upload/gmail/v1/users/me/messages/send",
            "/upload/gmail/v1/users/me/drafts",
        ]),
        Service::Drive => inside(&["/drive/v3/files", "/drive/v3/about"]),
    };
    known && matches!(method, "GET" | "POST" | "PUT" | "PATCH")
}

/// Nom acceptable pour Windows, sans jamais sortir du dossier choisi.
pub fn safe_name(name: &str) -> String {
    let clean: String = name
        .chars()
        .map(|c| match c {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => '_',
            // Caractères invisibles qui peuvent maquiller une extension.
            '\u{200E}' | '\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}' => '_',
            c if c.is_control() => '_',
            c => c,
        })
        .take(150)
        .collect();
    let clean = clean.trim().trim_end_matches(['.', ' ']);
    let stem = clean.split('.').next().unwrap_or("").to_uppercase();
    let port = |p: &str| {
        stem.strip_prefix(p)
            .is_some_and(|n| n.len() == 1 && n.as_bytes()[0].is_ascii_digit())
    };
    let reserved = ["CON", "PRN", "AUX", "NUL"].contains(&stem.as_str());
    if clean.is_empty() || reserved || port("COM") || port("LPT") {
        return format!("fichier {clean}").trim_end().to_owned();
    }
    clean.to_owned()
}

/// Contenu d'une pièce jointe donnée par Gmail.
pub fn read_attachment(bytes: &[u8]) -> Option<Vec<u8>> {
    #[derive(Deserialize)]
    struct Reply {
        data: String,
    }
    from_base64(&serde_json::from_slice::<Reply>(bytes).ok()?.data)
}

fn from_base64(text: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(text.len() * 3 / 4);
    let (mut bits, mut n) = (0u32, 0);
    for b in text.bytes() {
        let v = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'-' | b'+' => 62,
            b'_' | b'/' => 63,
            b'=' | b'\r' | b'\n' => continue,
            _ => return None,
        };
        bits = bits << 6 | u32::from(v);
        n += 6;
        if n >= 8 {
            n -= 8;
            out.push((bits >> n) as u8);
        }
    }
    Some(out)
}

/// Fiche d'un fichier ou d'un dossier à créer dans le Drive.
pub fn new_file(name: &str, parent: &str, folder: bool) -> String {
    #[derive(Serialize)]
    #[serde(rename_all = "camelCase")]
    struct New<'a> {
        name: &'a str,
        parents: [&'a str; 1],
        #[serde(skip_serializing_if = "Option::is_none")]
        mime_type: Option<&'a str>,
    }
    let new = New {
        name,
        parents: [parent],
        mime_type: folder.then_some("application/vnd.google-apps.folder"),
    };
    serde_json::to_string(&new).unwrap_or_default()
}

pub fn read_id(bytes: &[u8]) -> Option<String> {
    #[derive(Deserialize)]
    struct Reply {
        id: String,
    }
    Some(serde_json::from_slice::<Reply>(bytes).ok()?.id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::google::base64url;

    #[test]
    fn demandes_de_la_page() {
        let o = Order::read(
            r#"{"op":"api","id":3,"account":"a","host":"mail","method":"GET","path":"/x"}"#,
        );
        assert!(matches!(
            o,
            Some(Order::Api {
                id: 3,
                mail: false,
                ..
            })
        ));
        assert_eq!(Order::read(r#"{"op":"close"}"#), Some(Order::Close));
        assert_eq!(Order::read(r#"{"op":"effacer"}"#), None);
        assert_eq!(
            answer(2, 200, "{\"a\":\"é\"}"),
            r#"{"id":2,"status":200,"body":"{\"a\":\"é\"}"}"#
        );
        let t = Target {
            account: "a\"b".into(),
            ..Target::default()
        };
        assert_eq!(Target::read(&t.write()), Some(t));
    }

    #[test]
    fn rien_de_definitif() {
        let mail = |m: &str, p: &str| allowed(Service::Mail, m, p);
        let drive = |m: &str, p: &str| allowed(Service::Drive, m, p);
        assert!(mail("GET", "/gmail/v1/users/me/threads?q=a%20b"));
        assert!(mail("POST", "/gmail/v1/users/me/threads/1f/trash"));
        assert!(mail(
            "POST",
            "/upload/gmail/v1/users/me/messages/send?uploadType=media"
        ));
        assert!(drive("PATCH", "/drive/v3/files/1a?addParents=b"));
        for (m, p) in [
            ("DELETE", "/gmail/v1/users/me/threads/1f"),
            ("POST", "/gmail/v1/users/me/messages/batchDelete"),
            ("POST", "/gmail/v1/users/me/settings/forwardingAddresses"),
            ("GET", "/gmail/v1/users/me/threads/../settings/filters"),
            ("POST", "/gmail/v1/users/me/messages/batch%44elete"),
            ("GET", "/drive/v3/files"),
            ("GET", "/gmail/v1/users/me/threads x"),
        ] {
            assert!(!mail(m, p), "{m} {p}");
        }
        assert!(!drive("DELETE", "/drive/v3/files/1a"));
        assert!(!drive("POST", "/drive/v3/files/1a/permissions"));
    }

    #[test]
    fn noms_et_contenus() {
        assert_eq!(safe_name("..\\..\\a:b.txt"), ".._.._a_b.txt");
        assert_eq!(safe_name("facture\u{202E}fdp.exe"), "facture_fdp.exe");
        assert_eq!(safe_name(" . "), "fichier");
        assert_eq!(safe_name("con.txt"), "fichier con.txt");
        assert_eq!(safe_name("com1"), "fichier com1");
        assert_eq!(safe_name("Compte.pdf"), "Compte.pdf");
        for bytes in [&b""[..], b"a", b"ab", b"abc", &[0, 255, 128, 7]] {
            assert_eq!(from_base64(&base64url(bytes)).as_deref(), Some(bytes));
        }
        assert_eq!(
            read_attachment(br#"{"size":1,"data":"YQ=="}"#),
            Some(b"a".to_vec())
        );
        assert_eq!(from_base64("a b"), None);
        assert_eq!(
            new_file("A", "root", true),
            r#"{"name":"A","parents":["root"],"mimeType":"application/vnd.google-apps.folder"}"#
        );
    }
}
