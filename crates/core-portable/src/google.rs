//! Comptes Google : textes envoyés et réponses lues. Les widgets ne demandent que les titres ; le
//! contenu n'est lu que dans les fenêtres Mails et Drive, à l'ouverture d'un mail ou d'un fichier.

use crate::date::Moment;
use serde::{Deserialize, Serialize};

/// Mails : tout sauf la suppression définitive, que Google refuse alors lui-même. Drive : fichiers.
const SCOPES: [&str; 2] = [
    "https://www.googleapis.com/auth/gmail.modify",
    "https://www.googleapis.com/auth/drive",
];
/// Lignes demandées par compte.
pub const LINES: usize = 20;
/// Genre d'un dossier, tel qu'il est affiché.
pub const FOLDER: &str = "Dossier";

/// Identité de l'application chez Google, tirée du fichier fourni par Google.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Client {
    pub client_id: String,
    #[serde(default)]
    pub client_secret: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Key {
    pub email: String,
    pub refresh: String,
}

/// Ce que le coffre contient.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Safe {
    pub client: Option<Client>,
    #[serde(default)]
    pub keys: Vec<Key>,
}

impl Safe {
    pub fn read(bytes: &[u8]) -> Option<Self> {
        serde_json::from_slice(bytes).ok()
    }

    pub fn write(&self) -> Option<Vec<u8>> {
        serde_json::to_vec(self).ok()
    }

    /// Un compte reconnecté garde sa place.
    pub fn add(&mut self, key: Key) {
        match self.keys.iter_mut().find(|k| k.email == key.email) {
            Some(k) => *k = key,
            None => self.keys.push(key),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mail {
    pub id: String,
    pub thread: String,
    pub from: String,
    pub subject: String,
    /// Minutes depuis 1970, heure universelle.
    pub at: i64,
    pub unread: bool,
    pub starred: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct File {
    pub id: String,
    pub name: String,
    pub kind: &'static str,
    pub link: String,
    pub at: i64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Space {
    pub used: u64,
    /// Absent : place illimitée.
    pub limit: Option<u64>,
}

/// Fichier d'une application « de bureau » ; les autres sortes ne peuvent pas marcher ici.
pub fn read_client(bytes: &[u8]) -> Option<Client> {
    #[derive(Deserialize)]
    struct Reply {
        installed: Client,
    }
    let c = serde_json::from_slice::<Reply>(bytes).ok()?.installed;
    c.client_id
        .ends_with(".apps.googleusercontent.com")
        .then_some(c)
}

pub fn encode(t: &str) -> String {
    let mut out = String::with_capacity(t.len());
    for b in t.bytes() {
        if b.is_ascii_alphanumeric() || b"-._~".contains(&b) {
            out.push(b.into());
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

fn decode(t: &str) -> Option<String> {
    let mut out = Vec::with_capacity(t.len());
    let mut all = t.bytes();
    while let Some(b) = all.next() {
        out.push(match b {
            b'%' => {
                let mut digit = || char::from(all.next()?).to_digit(16);
                (digit()? * 16 + digit()?) as u8
            }
            b'+' => b' ',
            _ => b,
        });
    }
    String::from_utf8(out).ok()
}

/// Base 64 pour adresses, sans remplissage.
pub fn base64url(bytes: &[u8]) -> String {
    const ALL: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::new();
    for part in bytes.chunks(3) {
        let at = |i: usize| u32::from(part.get(i).copied().unwrap_or(0));
        let v = at(0) << 16 | at(1) << 8 | at(2);
        for i in 0..=part.len() {
            out.push(ALL[(v >> (18 - 6 * i) & 63) as usize].into());
        }
    }
    out
}

/// Page où l'utilisateur choisit son compte et donne son accord.
pub fn consent_url(c: &Client, redirect: &str, state: &str, challenge: &str) -> String {
    format!(
        "https://accounts.google.com/o/oauth2/v2/auth?response_type=code&access_type=offline&prompt=select_account%20consent&code_challenge_method=S256&code_challenge={}&state={}&redirect_uri={}&client_id={}&scope={}",
        encode(challenge),
        encode(state),
        encode(redirect),
        encode(&c.client_id),
        encode(&SCOPES.join(" "))
    )
}

/// Première ligne reçue du navigateur. `None` : ce n'est pas la réponse attendue.
/// `Some(None)` : l'utilisateur a refusé.
pub fn read_redirect(line: &str, state: &str) -> Option<Option<String>> {
    let target = line.strip_prefix("GET /?")?.split(' ').next()?;
    let get = |name: &str| {
        let mut all = target.split('&').filter_map(|p| p.split_once('='));
        all.find(|p| p.0 == name).and_then(|p| decode(p.1))
    };
    if get("state")? != state {
        return None;
    }
    match get("code") {
        Some(code) => Some(Some(code)),
        None => get("error").map(|_| None),
    }
}

fn identity(c: &Client) -> String {
    let secret = c.client_secret.as_deref().map(encode);
    let secret = secret.map_or(String::new(), |s| format!("&client_secret={s}"));
    format!("client_id={}{secret}", encode(&c.client_id))
}

pub fn exchange_body(c: &Client, code: &str, verifier: &str, redirect: &str) -> String {
    format!(
        "{}&grant_type=authorization_code&code={}&code_verifier={}&redirect_uri={}",
        identity(c),
        encode(code),
        encode(verifier),
        encode(redirect)
    )
}

pub fn refresh_body(c: &Client, refresh: &str) -> String {
    format!(
        "{}&grant_type=refresh_token&refresh_token={}",
        identity(c),
        encode(refresh)
    )
}

#[derive(Deserialize)]
pub struct Token {
    pub access_token: String,
    pub refresh_token: Option<String>,
    #[serde(default)]
    scope: String,
}

impl Token {
    /// Un compte ajouté avant les grandes fenêtres ne permet que de lire les titres.
    pub fn full(&self) -> bool {
        SCOPES
            .iter()
            .all(|s| self.scope.split(' ').any(|given| given == *s))
    }
}

pub fn read_token(bytes: &[u8]) -> Option<Token> {
    let t: Token = serde_json::from_slice(bytes).ok()?;
    // Il part dans un en-tête : aucun caractère qui pourrait en ajouter un autre.
    t.access_token
        .bytes()
        .all(|b| b.is_ascii_graphic())
        .then_some(t)
}

/// Dit en une demande si la boîte a changé.
pub const PROFILE_PATH: &str = "/gmail/v1/users/me/profile?fields=historyId";
pub const INBOX_PATH: &str = "/gmail/v1/users/me/labels/INBOX";
pub const ABOUT_PATH: &str = "/drive/v3/about?fields=user(emailAddress),storageQuota(limit,usage)";

pub fn list_path() -> String {
    format!("/gmail/v1/users/me/messages?labelIds=INBOX&maxResults={LINES}")
}

/// Mails correspondant à ce texte, comme dans la recherche de Gmail.
pub fn search_mail_path(text: &str) -> String {
    format!(
        "/gmail/v1/users/me/messages?maxResults=10&q={}",
        encode(text)
    )
}

pub fn mail_path(id: &str) -> String {
    format!(
        "/gmail/v1/users/me/messages/{}?format=metadata&metadataHeaders=From&metadataHeaders=Subject",
        encode(id)
    )
}

pub fn files_path() -> String {
    format!(
        "/drive/v3/files?pageSize={LINES}&orderBy=recency%20desc&q={}&fields=files(id,name,mimeType,webViewLink,modifiedTime)",
        encode("trashed=false and mimeType!='application/vnd.google-apps.folder'")
    )
}

const SHOWN: &str = "&fields=files(id,name,mimeType,webViewLink,modifiedTime)";

/// Derniers dossiers utilisés, parmi ceux du compte.
pub fn folders_path() -> String {
    let q = "mimeType='application/vnd.google-apps.folder' and trashed=false and 'me' in owners";
    format!(
        "/drive/v3/files?pageSize=6&orderBy=recency%20desc&q={}{SHOWN}",
        encode(q)
    )
}

/// Fichiers et dossiers dont le nom contient ce texte.
pub fn search_path(text: &str) -> String {
    let text = text.replace('\\', "\\\\").replace('\'', "\\'");
    let q = format!("name contains '{text}' and trashed=false");
    format!(
        "/drive/v3/files?pageSize={LINES}&orderBy=recency%20desc&q={}{SHOWN}",
        encode(&q)
    )
}

/// Mails non lus de la boîte de réception.
pub fn read_unread(bytes: &[u8]) -> Option<u32> {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Reply {
        #[serde(default)]
        messages_unread: u32,
    }
    Some(serde_json::from_slice::<Reply>(bytes).ok()?.messages_unread)
}

/// Repère qui change à chaque mouvement de la boîte.
pub fn read_history(bytes: &[u8]) -> Option<String> {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Reply {
        history_id: String,
    }
    Some(serde_json::from_slice::<Reply>(bytes).ok()?.history_id)
}

pub fn read_list(bytes: &[u8]) -> Option<Vec<String>> {
    #[derive(Deserialize)]
    struct One {
        id: String,
    }
    #[derive(Deserialize)]
    struct Reply {
        #[serde(default)]
        messages: Vec<One>,
    }
    let r: Reply = serde_json::from_slice(bytes).ok()?;
    Some(r.messages.into_iter().map(|m| m.id).take(LINES).collect())
}

/// « "Nom" <adresse> » devient « Nom ».
fn sender(from: &str) -> String {
    let name = from.split('<').next().unwrap_or("");
    let name = name.trim().trim_matches('"').trim();
    if name.is_empty() {
        from.trim().trim_matches(['<', '>']).to_owned()
    } else {
        name.to_owned()
    }
}

pub fn read_mail(bytes: &[u8]) -> Option<Mail> {
    #[derive(Deserialize)]
    struct Header {
        name: String,
        value: String,
    }
    #[derive(Default, Deserialize)]
    struct Payload {
        #[serde(default)]
        headers: Vec<Header>,
    }
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Reply {
        id: String,
        #[serde(default)]
        thread_id: String,
        #[serde(default)]
        label_ids: Vec<String>,
        internal_date: String,
        #[serde(default)]
        payload: Payload,
    }
    let r: Reply = serde_json::from_slice(bytes).ok()?;
    let get = |name: &str| {
        let mut all = r.payload.headers.iter();
        all.find(|h| h.name.eq_ignore_ascii_case(name))
            .map_or("", |h| h.value.trim())
    };
    let subject = match get("Subject") {
        "" => "(sans objet)",
        s => s,
    };
    Some(Mail {
        from: sender(get("From")),
        subject: subject.into(),
        at: r.internal_date.parse::<i64>().ok()?.div_euclid(60_000),
        unread: r.label_ids.iter().any(|l| l == "UNREAD"),
        starred: r.label_ids.iter().any(|l| l == "STARRED"),
        id: r.id,
        thread: r.thread_id,
    })
}

/// « 2026-12-23T15:04:05.000Z », en minutes depuis 1970.
fn read_time(t: &str) -> Option<i64> {
    let n = |from: usize, to: usize| t.get(from..to)?.parse::<u32>().ok();
    let day = Moment::date(n(0, 4)? as i32, n(5, 7)?, n(8, 10)?);
    let (hour, minute) = (n(11, 13)?, n(14, 16)?);
    (day.valid() && hour < 24 && minute < 60)
        .then(|| day.days() * 1440 + i64::from(hour * 60 + minute))
}

fn kind(mime: &str) -> &'static str {
    match mime {
        "application/vnd.google-apps.folder" => FOLDER,
        "application/vnd.google-apps.document" => "Docs",
        "application/vnd.google-apps.spreadsheet" => "Sheets",
        "application/vnd.google-apps.presentation" => "Slides",
        "application/vnd.google-apps.form" => "Forms",
        "application/pdf" => "PDF",
        m if m.starts_with("image/") => "Image",
        m if m.starts_with("video/") => "Vidéo",
        m if m.starts_with("audio/") => "Audio",
        m if m.contains("zip") || m.contains("compressed") => "Archive",
        _ => "Fichier",
    }
}

pub fn read_files(bytes: &[u8]) -> Option<Vec<File>> {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct One {
        id: String,
        name: String,
        mime_type: String,
        web_view_link: Option<String>,
        modified_time: String,
    }
    #[derive(Deserialize)]
    struct Reply {
        #[serde(default)]
        files: Vec<One>,
    }
    let r: Reply = serde_json::from_slice(bytes).ok()?;
    let all = r.files.into_iter().filter_map(|f| {
        Some(File {
            id: f.id,
            name: f.name,
            kind: kind(&f.mime_type),
            link: f.web_view_link.unwrap_or_default(),
            at: read_time(&f.modified_time)?,
        })
    });
    Some(all.collect())
}

/// Adresse du compte et place occupée.
pub fn read_about(bytes: &[u8]) -> Option<(String, Space)> {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct User {
        email_address: String,
    }
    #[derive(Default, Deserialize)]
    struct Quota {
        limit: Option<String>,
        usage: Option<String>,
    }
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Reply {
        user: User,
        #[serde(default)]
        storage_quota: Quota,
    }
    let r: Reply = serde_json::from_slice(bytes).ok()?;
    let number = |t: Option<String>| t.and_then(|t| t.parse().ok());
    let space = Space {
        used: number(r.storage_quota.usage).unwrap_or(0),
        limit: number(r.storage_quota.limit).filter(|l| *l > 0),
    };
    Some((r.user.email_address, space))
}

/// Page web d'un mail, dans le bon compte.
pub fn mail_link(email: &str, id: Option<&str>) -> String {
    let place = id.map_or("inbox".into(), |id| format!("all/{}", encode(id)));
    format!(
        "https://mail.google.com/mail/u/?authuser={}#{place}",
        encode(email)
    )
}

/// Page web d'un fichier, ou l'accueil du Drive. Toute autre adresse que Google est refusée.
pub fn file_link(email: &str, link: &str) -> String {
    let known = [
        "https://docs.google.com/",
        "https://drive.google.com/",
        "https://sheets.google.com/",
    ];
    let link = if known.iter().any(|k| link.starts_with(k)) {
        link
    } else {
        "https://drive.google.com/drive/my-drive"
    };
    let (page, mark) = link.split_once('#').unwrap_or((link, ""));
    let join = if page.contains('?') { '&' } else { '?' };
    let mark = if mark.is_empty() {
        String::new()
    } else {
        format!("#{mark}")
    };
    format!("{page}{join}authuser={}{mark}", encode(email))
}

/// Heure si c'est aujourd'hui, sinon le jour. Les deux dates sont locales.
pub fn when(now: Moment, at: Moment) -> String {
    match now.days() - at.days() {
        i64::MIN..=0 => format!("{:02}:{:02}", at.hour, at.minute),
        1 => "hier".into(),
        _ => format!("{:02}/{:02}", at.day, at.month),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn client() -> Client {
        Client {
            client_id: "12-ab.apps.googleusercontent.com".into(),
            client_secret: Some("s&t".into()),
        }
    }

    #[test]
    fn connexion() {
        let file = br#"{"installed":{"client_id":"12-ab.apps.googleusercontent.com","client_secret":"s&t","auth_uri":"x"}}"#;
        assert_eq!(read_client(file), Some(client()));
        assert_eq!(read_client(br#"{"web":{"client_id":"a"}}"#), None);
        assert_eq!(read_client(br#"{"installed":{"client_id":"a"}}"#), None);
        // Exemple de la norme PKCE (RFC 7636, annexe A).
        let bytes = [
            116, 24, 223, 180, 151, 153, 224, 37, 79, 250, 96, 125, 216, 173, 187, 186, 22, 212,
            37, 77, 105, 214, 191, 240, 91, 88, 5, 88, 83, 132, 141, 121,
        ];
        let text = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";
        assert_eq!(base64url(&bytes), text);
        assert_eq!(base64url(b"a"), "YQ");
        let url = consent_url(&client(), "http://127.0.0.1:90", "é", "c");
        assert!(url.contains("redirect_uri=http%3A%2F%2F127.0.0.1%3A90&"));
        assert!(url.contains("state=%C3%A9&"));
        assert!(refresh_body(&client(), "1//x").ends_with("&refresh_token=1%2F%2Fx"));
        assert!(refresh_body(&client(), "x").contains("&client_secret=s%26t&"));
    }

    #[test]
    fn retour_du_navigateur() {
        let ok = "GET /?state=abc&code=4%2F0Ab-c&scope=x HTTP/1.1";
        assert_eq!(read_redirect(ok, "abc"), Some(Some("4/0Ab-c".into())));
        assert_eq!(read_redirect(ok, "autre"), None);
        let no = "GET /?error=access_denied&state=abc HTTP/1.1";
        assert_eq!(read_redirect(no, "abc"), Some(None));
        for line in ["GET /favicon.ico HTTP/1.1", "", "GET /?code=a HTTP/1.1"] {
            assert_eq!(read_redirect(line, "abc"), None);
        }
        assert_eq!(decode("%C3%A9+a"), Some("é a".into()));
        assert_eq!(decode("%C"), None);
        assert!(read_token(b"{\"access_token\":\"a\\r\\nb\"}").is_none());
        let full = |scope: &str| {
            let text = format!(r#"{{"access_token":"a","scope":"{scope}"}}"#);
            read_token(text.as_bytes()).unwrap().full()
        };
        assert!(full(&format!("{} {}", SCOPES[1], SCOPES[0])));
        assert!(!full("https://www.googleapis.com/auth/gmail.metadata"));
        assert!(!full(&format!("{} {}.file", SCOPES[0], SCOPES[1])));
    }

    #[test]
    fn mails() {
        let m = read_mail(
            br#"{"id":"1f","labelIds":["UNREAD","INBOX"],"internalDate":"1798000000000",
            "payload":{"headers":[{"name":"from","value":"\"Lou D.\" <lou@exemple.fr>"},
            {"name":"Subject","value":""}]}}"#,
        )
        .unwrap();
        assert_eq!((m.from.as_str(), m.unread), ("Lou D.", true));
        assert_eq!((m.subject.as_str(), m.at), ("(sans objet)", 29_966_666));
        assert_eq!(sender("<a@b.fr>"), "a@b.fr");
        assert_eq!(read_list(br#"{"resultSizeEstimate":0}"#), Some(vec![]));
        assert_eq!(read_unread(br#"{"messagesUnread":12}"#), Some(12));
        assert_eq!(read_mail(b"{}"), None);
    }

    #[test]
    fn fichiers() {
        let all = read_files(
            br#"{"files":[{"id":"1","name":"Plan","mimeType":"application/pdf","modifiedTime":"1970-01-02T01:05:00.000Z",
            "webViewLink":"https://drive.google.com/file/d/1/view?usp=x"},
            {"id":"2","name":"b","mimeType":"x","modifiedTime":"hier"}]}"#,
        )
        .unwrap();
        assert_eq!((all.len(), all[0].kind, all[0].at), (1, "PDF", 1440 + 65));
        assert_eq!(
            file_link("a@b.fr", &all[0].link),
            "https://drive.google.com/file/d/1/view?usp=x&authuser=a%40b.fr"
        );
        assert!(file_link("a", "file:///c:/x").starts_with("https://drive.google.com/drive/"));
        let (email, space) = read_about(
            br#"{"user":{"emailAddress":"a@b.fr"},"storageQuota":{"limit":"100","usage":"40"}}"#,
        )
        .unwrap();
        assert_eq!(
            (email.as_str(), space.used, space.limit),
            ("a@b.fr", 40, Some(100))
        );
    }

    #[test]
    fn coffre_et_dates() {
        let key = |refresh: &str| Key {
            email: "a@b.fr".into(),
            refresh: refresh.into(),
        };
        let mut s = Safe::default();
        s.add(key("1"));
        s.add(key("2"));
        assert_eq!(s.keys, [key("2")]);
        let now = Moment::from_minutes(1440 * 40 + 600);
        assert_eq!(when(now, Moment::from_minutes(1440 * 40 + 65)), "01:05");
        assert_eq!(when(now, Moment::from_minutes(1440 * 39)), "hier");
        assert_eq!(when(now, Moment::from_minutes(0)), "01/01");
    }

    #[test]
    fn recherche_protegee() {
        let path = search_mail_path("a&b=c d#e");
        assert!(path.ends_with("&q=a%26b%3Dc%20d%23e"), "{path}");
        let id = read_history(br#"{"historyId":"987"}"#);
        assert_eq!(id.as_deref(), Some("987"));
        assert_eq!(read_history(b"{}"), None);
        // Une apostrophe ne doit pas fermer le texte cherché.
        let p = search_path("l'été \\ x");
        assert!(p.contains(&encode("name contains 'l\\'été \\\\ x' and trashed=false")));
        assert!(!p.contains(' '));
    }
}
