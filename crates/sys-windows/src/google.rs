//! Comptes Google : connexion par le navigateur, coffre chiffré par Windows, lecture des titres.
//!
//! Lucarne ne voit jamais le mot de passe. Google lui remet une clé par compte, gardée dans un
//! fichier que seul ce compte Windows peut ouvrir.

use crate::update::sha256;
use crate::web::{Host, send};
use crate::{data_dir, launch};
use core_portable::files::{read_limited, write_atomic};
use core_portable::google::{self as text, Client, File, Key, Mail, Safe, Space};
use std::io::{Read, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{HLOCAL, LocalFree};
use windows::Win32::Security::Cryptography::{
    BCRYPT_USE_SYSTEM_PREFERRED_RNG, BCryptGenRandom, CRYPT_INTEGER_BLOB,
    CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData,
};
use windows::core::PCWSTR;

const SAFE: &str = "google.dat";
/// Temps laissé pour finir dans le navigateur.
const PATIENCE: Duration = Duration::from_secs(5 * 60);
const MAX: usize = 512 * 1024;

/// Un seul changement du coffre à la fois.
static LOCK: Mutex<()> = Mutex::new(());

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Failure {
    /// L'utilisateur a refusé, ou n'a pas fini à temps.
    Given,
    /// Google n'a pas répondu comme prévu.
    Google,
    /// Une des deux API n'est pas activée, ou une case d'accord est restée vide.
    Denied,
    /// Le coffre n'a pas pu être écrit.
    Disk,
}

/// Ce qu'un relevé a donné. Une partie absente n'a pas pu être lue cette fois.
#[derive(Debug, Clone, Default)]
pub struct Fresh {
    pub email: String,
    /// La clé n'est plus acceptée : il faut se reconnecter.
    pub expired: bool,
    pub unread: Option<u32>,
    pub mails: Option<Vec<Mail>>,
    pub files: Option<Vec<File>>,
    pub space: Option<Space>,
}

fn place() -> Option<PathBuf> {
    Some(data_dir()?.join(SAFE))
}

/// Chiffre ou déchiffre pour ce compte Windows.
fn dpapi(bytes: &[u8], close: bool) -> Option<Vec<u8>> {
    let input = CRYPT_INTEGER_BLOB {
        cbData: bytes.len() as u32,
        pbData: bytes.as_ptr().cast_mut(),
    };
    let mut out = CRYPT_INTEGER_BLOB::default();
    let quiet = CRYPTPROTECT_UI_FORBIDDEN;
    // SAFETY: l'entrée est seulement lue et vit pendant l'appel ; la sortie, allouée par Windows,
    // est copiée puis libérée une seule fois.
    unsafe {
        if close {
            CryptProtectData(&input, PCWSTR::null(), None, None, None, quiet, &mut out)
        } else {
            CryptUnprotectData(&input, None, None, None, None, quiet, &mut out)
        }
        .ok()?;
        let copy = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
        let _ = LocalFree(Some(HLOCAL(out.pbData.cast())));
        Some(copy)
    }
}

fn open(path: &Path) -> Option<Safe> {
    Safe::read(&dpapi(&read_limited(path, MAX as u64).ok()?, false)?)
}

fn close(path: &Path, s: &Safe) -> bool {
    s.write()
        .and_then(|b| dpapi(&b, true))
        .is_some_and(|b| write_atomic(path, &b).is_ok())
}

pub fn load() -> Safe {
    place().and_then(|p| open(&p)).unwrap_or_default()
}

fn change(f: impl FnOnce(&mut Safe)) -> bool {
    let _alone = LOCK.lock();
    let Some(path) = place() else { return false };
    let mut s = match open(&path) {
        Some(s) => s,
        None => {
            // Un coffre illisible est mis de côté, jamais écrasé.
            let _ = std::fs::rename(&path, path.with_extension("illisible"));
            Safe::default()
        }
    };
    f(&mut s);
    close(&path, &s)
}

/// Range l'identité fournie par Google. `false` : ce n'est pas le bon fichier.
pub fn import(file: &Path) -> bool {
    let client = read_limited(file, 64 * 1024)
        .ok()
        .and_then(|b| text::read_client(&b));
    client.is_some_and(|c| change(|s| s.client = Some(c)))
}

pub fn remove(email: &str) -> bool {
    change(|s| s.keys.retain(|k| k.email != email))
}

fn random() -> Option<String> {
    let mut bytes = [0; 32];
    // SAFETY: écrit seulement dans le tampon donné.
    unsafe { BCryptGenRandom(None, &mut bytes, BCRYPT_USE_SYSTEM_PREFERRED_RNG) }
        .is_ok()
        .then(|| text::base64url(&bytes))
}

/// Ouvre le navigateur, attend l'accord, puis range la clé. Lent : hors du fil d'affichage.
pub fn connect() -> Result<String, Failure> {
    let client = load().client.ok_or(Failure::Google)?;
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).map_err(|_| Failure::Google)?;
    let port = listener.local_addr().map_err(|_| Failure::Google)?.port();
    let redirect = format!("http://127.0.0.1:{port}");
    let (state, verifier) = random().zip(random()).ok_or(Failure::Google)?;
    let challenge = sha256(verifier.as_bytes()).ok_or(Failure::Google)?;
    let challenge = text::base64url(&challenge);
    launch::browse(&text::consent_url(&client, &redirect, &state, &challenge));
    let code = wait(&listener, &state).ok_or(Failure::Given)?;
    drop(listener);
    let body = text::exchange_body(&client, &code, &verifier, &redirect);
    let token = post(&body)
        .filter(|r| r.0 == 200)
        .and_then(|r| text::read_token(&r.1))
        .ok_or(Failure::Google)?;
    let refresh = token.refresh_token.ok_or(Failure::Google)?;
    let about = get(Host::Drive, text::ABOUT_PATH, &token.access_token);
    let inbox = get(Host::Mail, text::INBOX_PATH, &token.access_token);
    let refused = |r: &Option<(u32, Vec<u8>)>| r.as_ref().is_some_and(|r| r.0 == 403);
    if refused(&about) || refused(&inbox) {
        return Err(Failure::Denied);
    }
    let (email, _) = about
        .and_then(|r| text::read_about(&r.1))
        .ok_or(Failure::Google)?;
    let key = Key {
        email: email.clone(),
        refresh,
    };
    change(|s| s.add(key)).then_some(email).ok_or(Failure::Disk)
}

/// Attend la réponse du navigateur sur ce PC seulement.
fn wait(listener: &TcpListener, state: &str) -> Option<String> {
    listener.set_nonblocking(true).ok()?;
    let end = Instant::now() + PATIENCE;
    while Instant::now() < end {
        let Ok((stream, _)) = listener.accept() else {
            std::thread::sleep(Duration::from_millis(150));
            continue;
        };
        // Un autre programme, ou l'icône de la page : on continue d'attendre.
        if let Some(answer) = read_answer(stream, state) {
            return answer;
        }
    }
    None
}

fn read_answer(mut stream: TcpStream, state: &str) -> Option<Option<String>> {
    stream.set_nonblocking(false).ok()?;
    let limit = Some(Duration::from_secs(3));
    stream.set_read_timeout(limit).ok()?;
    stream.set_write_timeout(limit).ok()?;
    let (mut all, mut part) = (Vec::new(), [0; 2048]);
    while all.len() < 16 * 1024 && !all.windows(2).any(|w| w == b"\r\n") {
        match stream.read(&mut part) {
            Ok(n) if n > 0 => all.extend_from_slice(&part[..n]),
            _ => break,
        }
    }
    let seen = String::from_utf8_lossy(&all);
    let answer = text::read_redirect(seen.lines().next().unwrap_or(""), state);
    let words = match &answer {
        Some(Some(_)) => "C'est bon. Tu peux fermer cette page et revenir à Lucarne.",
        Some(None) => "Connexion annulée. Tu peux fermer cette page.",
        None => "Rien à voir ici.",
    };
    let page = format!(
        "<!doctype html><meta charset=utf-8><title>Lucarne</title><body style=\"font:18px system-ui;margin:20vh auto;max-width:30em;text-align:center\">{words}"
    );
    let _ = write!(
        stream,
        "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{page}",
        page.len()
    );
    answer
}

fn post(body: &str) -> Option<(u32, Vec<u8>)> {
    let kind = "Content-Type: application/x-www-form-urlencoded";
    send(Host::Tokens, "/token", MAX, kind, Some(body))
}

fn get(host: Host, path: &str, access: &str) -> Option<(u32, Vec<u8>)> {
    let key = format!("Authorization: Bearer {access}");
    send(host, path, MAX, &key, None)
}

/// Relève tous les comptes. Lent : hors du fil d'affichage.
pub fn refresh() -> Vec<Fresh> {
    let safe = load();
    let Some(client) = safe.client else {
        return vec![];
    };
    safe.keys.iter().map(|k| look(&client, k)).collect()
}

fn look(client: &Client, key: &Key) -> Fresh {
    let mut out = Fresh {
        email: key.email.clone(),
        ..Fresh::default()
    };
    let Some((status, body)) = post(&text::refresh_body(client, &key.refresh)) else {
        return out;
    };
    let Some(token) = text::read_token(&body).filter(|_| status == 200) else {
        out.expired = (400..=401).contains(&status);
        return out;
    };
    let read = |host, path: &str| {
        get(host, path, &token.access_token)
            .filter(|r| r.0 == 200)
            .map(|r| r.1)
    };
    out.unread = read(Host::Mail, text::INBOX_PATH).and_then(|b| text::read_unread(&b));
    out.mails = read(Host::Mail, &text::list_path())
        .and_then(|b| text::read_list(&b))
        .map(|ids| {
            let one = |id: &String| read(Host::Mail, &text::mail_path(id));
            ids.iter()
                .filter_map(|id| text::read_mail(&one(id)?))
                .collect()
        });
    out.files = read(Host::Drive, &text::files_path()).and_then(|b| text::read_files(&b));
    let about = read(Host::Drive, text::ABOUT_PATH).and_then(|b| text::read_about(&b));
    out.space = about.map(|a| a.1);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn coffre_chiffre() {
        let path = std::env::temp_dir().join(format!("lucarne-coffre-{}", std::process::id()));
        let mut s = Safe::default();
        s.add(Key {
            email: "a@b.fr".into(),
            refresh: "cle-secrete".into(),
        });
        assert!(close(&path, &s));
        let raw = std::fs::read(&path).unwrap();
        assert!(!raw.windows(11).any(|w| w == b"cle-secrete"));
        assert_eq!(open(&path), Some(s));
        std::fs::write(&path, b"abime").unwrap();
        assert_eq!(open(&path), None);
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn reponse_du_navigateur() {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let at = listener.local_addr().unwrap();
        let ask = move |target: &str| {
            let mut s = TcpStream::connect(at).unwrap();
            write!(s, "GET {target} HTTP/1.1\r\nHost: x\r\n\r\n").unwrap();
            let mut out = String::new();
            s.read_to_string(&mut out).unwrap();
            out
        };
        let browser = std::thread::spawn(move || {
            // Un intrus d'abord : il ne doit pas arrêter l'attente.
            assert!(ask("/?state=faux&code=vol").contains("Rien à voir"));
            ask("/?state=bon&code=4%2Fa")
        });
        assert_eq!(wait(&listener, "bon"), Some("4/a".into()));
        assert!(browser.join().unwrap().contains("C'est bon"));
        assert_ne!(random(), random());
    }
}
