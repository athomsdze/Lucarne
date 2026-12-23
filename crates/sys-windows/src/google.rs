//! Comptes Google : connexion par le navigateur, coffre chiffré par Windows, mails et fichiers.
//!
//! Lucarne ne voit jamais le mot de passe. Google lui remet une clé par compte, gardée dans un
//! fichier que seul ce compte Windows peut ouvrir.

use crate::update::sha256;
use crate::web::{self, Answer, Call, Host, send};
use crate::{data_dir, launch};
use core_portable::bridge::{self, Service, allowed, new_file, read_id};
use core_portable::files::{read_limited, write_atomic};
use core_portable::google::{self as text, Client, File, Key, Mail, Safe, Space};
use std::collections::HashMap;
use std::io::{Read, Seek, SeekFrom, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};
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

/// Repère, mails non lus et derniers mails d'une boîte.
type Seen = (String, u32, Vec<Mail>);
/// Dernier relevé de chaque boîte : inutile de relire vingt mails quand rien n'a changé.
static BOXES: LazyLock<Mutex<HashMap<String, Seen>>> = LazyLock::new(Mutex::default);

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
    /// Les grandes fenêtres et les boutons demandent un nouvel accord.
    pub narrow: bool,
    pub unread: Option<u32>,
    pub mails: Option<Vec<Mail>>,
    pub files: Option<Vec<File>>,
    /// Derniers dossiers utilisés.
    pub folders: Option<Vec<File>>,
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
/// hint : compte à proposer d'abord.
pub fn connect(hint: &str) -> Result<String, Failure> {
    let client = load().client.ok_or(Failure::Google)?;
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).map_err(|_| Failure::Google)?;
    let port = listener.local_addr().map_err(|_| Failure::Google)?.port();
    let redirect = format!("http://127.0.0.1:{port}");
    let (state, verifier) = random().zip(random()).ok_or(Failure::Google)?;
    let challenge = sha256(verifier.as_bytes()).ok_or(Failure::Google)?;
    let challenge = text::base64url(&challenge);
    let mut url = text::consent_url(&client, &redirect, &state, &challenge);
    if !hint.is_empty() {
        url += &format!("&login_hint={}", text::encode(hint));
    }
    launch::browse(&url);
    let code = wait(&listener, &state).ok_or(Failure::Given)?;
    drop(listener);
    let body = text::exchange_body(&client, &code, &verifier, &redirect);
    let token = post(&body)
        .filter(|r| r.0 == 200)
        .and_then(|r| text::read_token(&r.1))
        .ok_or(Failure::Google)?;
    if !token.full() {
        return Err(Failure::Denied);
    }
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

/// Pourquoi un compte ne peut pas être utilisé. Les nombres sont ceux que la page connaît.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
pub enum Block {
    Offline = 0,
    /// La clé n'est plus acceptée.
    Expired = 461,
    /// Compte ajouté quand Lucarne ne lisait que les titres.
    Narrow = 460,
    /// Demande hors de la liste permise.
    Refused = 462,
    /// Arrêté par l'utilisateur.
    Stopped = 463,
    /// Fichier illisible, ou disque plein.
    Disk = 464,
}

struct Access {
    token: String,
    full: bool,
    until: Instant,
}

/// Accès aux comptes pour les fenêtres Mails et Drive, et pour les actions des widgets.
#[derive(Default)]
pub struct Session {
    open: Mutex<HashMap<String, Access>>,
}

/// Morceau d'envoi : Google demande un multiple de 256 Ko.
const PIECE: usize = 8 * 1024 * 1024;

impl Session {
    /// Oublie les accès : un compte vient d'être ajouté ou retiré.
    pub fn forget(&self) {
        if let Ok(mut all) = self.open.lock() {
            all.clear();
        }
        if let Ok(mut boxes) = BOXES.lock() {
            boxes.clear();
        }
    }

    fn token(&self, email: &str) -> Result<String, Block> {
        let mut all = self.open.lock().map_err(|_| Block::Offline)?;
        let ready = all.get(email).filter(|a| a.until > Instant::now());
        if ready.is_none() {
            let safe = load();
            let client = safe.client.ok_or(Block::Expired)?;
            let key = safe.keys.iter().find(|k| k.email == email);
            let key = key.ok_or(Block::Expired)?;
            let reply = post(&text::refresh_body(&client, &key.refresh));
            let (status, body) = reply.ok_or(Block::Offline)?;
            let token = text::read_token(&body).filter(|_| status == 200);
            let token = token.ok_or(if (400..=401).contains(&status) {
                Block::Expired
            } else {
                Block::Offline
            })?;
            let access = Access {
                full: token.full(),
                token: token.access_token,
                // Google donne une heure.
                until: Instant::now() + Duration::from_secs(50 * 60),
            };
            all.insert(email.into(), access);
        }
        match all.get(email) {
            Some(a) if a.full => Ok(a.token.clone()),
            _ => Err(Block::Narrow),
        }
    }

    /// Demande de la page, après contrôle.
    pub fn api(
        &self,
        email: &str,
        service: Service,
        verb: &str,
        path: &str,
        (kind, body): (&str, &[u8]),
        max: usize,
    ) -> Result<(u32, Vec<u8>), Block> {
        if !allowed(service, verb, path) {
            return Err(Block::Refused);
        }
        let token = self.token(email)?;
        let mut headers = format!("Authorization: Bearer {token}");
        if verb != "GET" {
            headers += &format!("\r\nContent-Type: {kind}");
        }
        let call = Call {
            host: host(service),
            verb,
            path,
            headers: &headers,
            body,
            patience: 60_000,
        };
        let (answer, bytes) = web::read(&call, max).ok_or(Block::Offline)?;
        Ok((answer.status, bytes))
    }

    /// Action simple sur une conversation, depuis un widget.
    pub fn touch(&self, email: &str, thread: &str, action: Action) -> Result<(), Block> {
        let (end, body) = match action {
            Action::Trash => ("trash", ""),
            Action::Untrash => ("untrash", ""),
            Action::Star(true) => ("modify", r#"{"addLabelIds":["STARRED"]}"#),
            Action::Star(false) => ("modify", r#"{"removeLabelIds":["STARRED"]}"#),
        };
        let path = format!("/gmail/v1/users/me/threads/{thread}/{end}");
        let body = (JSON, body.as_bytes());
        match self.api(email, Service::Mail, "POST", &path, body, MAX)?.0 {
            200..=299 => Ok(()),
            _ => Err(Block::Offline),
        }
    }

    /// Mails trouvés par Gmail, un par conversation, les plus récents d'abord.
    pub fn search_mails(&self, email: &str, what: &str) -> Result<Vec<Mail>, Block> {
        let get = |path: &str| {
            let (status, body) = self.api(email, Service::Mail, "GET", path, (JSON, &[]), MAX)?;
            (status == 200).then_some(body).ok_or(Block::Offline)
        };
        let ids = text::read_list(&get(&text::search_mail_path(what))?).ok_or(Block::Offline)?;
        // Ensemble : dix lectures l'une après l'autre se feraient attendre.
        let mut all: Vec<Mail> = std::thread::scope(|s| {
            let one = |id: &String| text::read_mail(&get(&text::mail_path(id)).ok()?);
            let jobs: Vec<_> = ids.iter().map(|id| s.spawn(move || one(id))).collect();
            jobs.into_iter()
                .filter_map(|j| j.join().ok().flatten())
                .collect()
        });
        all.sort_by_key(|m| std::cmp::Reverse(m.at));
        let mut seen = std::collections::HashSet::new();
        all.retain(|m| seen.insert(m.thread.clone()));
        Ok(all)
    }

    /// Fichiers et dossiers dont le nom contient ce texte.
    pub fn search(&self, email: &str, what: &str) -> Result<Vec<File>, Block> {
        let path = text::search_path(what);
        let (status, body) = self.api(email, Service::Drive, "GET", &path, (JSON, &[]), MAX)?;
        let all = text::read_files(&body).filter(|_| status == 200);
        all.ok_or(Block::Offline)
    }

    /// Envoie un fichier ou un dossier entier. `progress` reçoit les octets partis et rend `false`
    /// pour arrêter.
    pub fn upload(
        &self,
        email: &str,
        file: &Path,
        parent: &str,
        progress: &mut dyn FnMut(u64) -> bool,
    ) -> Result<(), Block> {
        let info = std::fs::symlink_metadata(file).map_err(|_| Block::Disk)?;
        let name = file.file_name().ok_or(Block::Disk)?.to_string_lossy();
        if info.is_dir() {
            let body = new_file(&name, parent, true);
            let path = "/drive/v3/files?fields=id";
            let body = (JSON, body.as_bytes());
            let (_, reply) = self.api(email, Service::Drive, "POST", path, body, MAX)?;
            let id = read_id(&reply).ok_or(Block::Offline)?;
            for one in std::fs::read_dir(file).map_err(|_| Block::Disk)?.flatten() {
                self.upload(email, &one.path(), &id, progress)?;
            }
            return Ok(());
        }
        // Un raccourci vers un autre dossier n'est pas suivi.
        if !info.is_file() {
            return Ok(());
        }
        let mut source = std::fs::File::open(file).map_err(|_| Block::Disk)?;
        let total = source.metadata().map_err(|_| Block::Disk)?.len();
        let headers = format!(
            "Authorization: Bearer {}\r\nContent-Type: {JSON}\r\nX-Upload-Content-Length: {total}",
            self.token(email)?
        );
        let body = new_file(&name, parent, false);
        let start = Call {
            host: Host::Drive,
            verb: "POST",
            path: "/upload/drive/v3/files?uploadType=resumable&fields=id",
            headers: &headers,
            body: body.as_bytes(),
            patience: 60_000,
        };
        let (answer, _) = web::read(&start, MAX).ok_or(Block::Offline)?;
        let place = answer.location.filter(|_| answer.status == 200);
        // L'adresse de la suite doit rester chez Google.
        let place = place.as_deref().and_then(|p| {
            p.strip_prefix("https://www.googleapis.com")
                .filter(|p| p.starts_with("/upload/drive/v3/files?"))
        });
        let place = place.ok_or(Block::Offline)?;
        let (mut at, mut tries) = (0u64, 0);
        let mut piece = Vec::new();
        loop {
            piece.clear();
            source
                .seek(SeekFrom::Start(at))
                .and_then(|_| (&mut source).take(PIECE as u64).read_to_end(&mut piece))
                .map_err(|_| Block::Disk)?;
            if piece.is_empty() && at < total {
                // Le fichier a raccourci pendant l'envoi.
                return Err(Block::Disk);
            }
            let end = at + piece.len() as u64;
            let headers = if total == 0 {
                String::new()
            } else {
                format!("Content-Range: bytes {at}-{}/{total}", end - 1)
            };
            let answer = put(place, &headers, &piece);
            let next = match &answer {
                Some(a) if (200..=201).contains(&a.status) => {
                    progress(piece.len() as u64);
                    return Ok(());
                }
                Some(a) if a.status == 308 => received(a),
                Some(a) if a.status < 500 => return Err(Block::Offline),
                _ => None,
            };
            let next = match next {
                Some(n) => {
                    tries = 0;
                    n
                }
                // Coupure : on demande à Google où il en est.
                None => {
                    tries += 1;
                    if tries > 4 || !progress(0) {
                        return Err(Block::Offline);
                    }
                    std::thread::sleep(Duration::from_secs(1 << tries));
                    let ask = format!("Content-Range: bytes */{total}");
                    match put(place, &ask, &[]) {
                        Some(a) if (200..=201).contains(&a.status) => return Ok(()),
                        Some(a) if a.status == 308 => received(&a).unwrap_or(0),
                        _ => at,
                    }
                }
            };
            if !progress(next.saturating_sub(at)) {
                return Err(Block::Stopped);
            }
            at = next;
        }
    }

    /// Range un fichier dans Téléchargements, sans jamais en remplacer un autre.
    pub fn download(
        &self,
        email: &str,
        (path, name): (&str, &str),
        attachment: bool,
        progress: &mut dyn FnMut(u64) -> bool,
    ) -> Result<PathBuf, Block> {
        let folder = crate::personal::downloads().ok_or(Block::Disk)?;
        let service = if attachment {
            Service::Mail
        } else {
            Service::Drive
        };
        if !allowed(service, "GET", path) {
            return Err(Block::Refused);
        }
        if attachment {
            let (status, bytes) = self.api(email, service, "GET", path, (JSON, &[]), BIG)?;
            let bytes = bridge::read_attachment(&bytes).filter(|_| status == 200);
            let bytes = bytes.ok_or(Block::Offline)?;
            let (mut file, to) = fresh_file(&folder, name).ok_or(Block::Disk)?;
            file.write_all(&bytes).map_err(|_| Block::Disk)?;
            from_internet(&to);
            return Ok(to);
        }
        let headers = format!("Authorization: Bearer {}", self.token(email)?);
        let (mut file, to) = fresh_file(&folder, name).ok_or(Block::Disk)?;
        let call = Call {
            host: Host::Drive,
            verb: "GET",
            path,
            headers: &headers,
            body: &[],
            patience: 60_000,
        };
        let mut problem = Block::Offline;
        let done = web::stream(&call, &mut |status, part| {
            if status != 200 {
                return true;
            }
            if file.write_all(part).is_err() {
                problem = Block::Disk;
                return false;
            }
            let go = progress(part.len() as u64);
            if !go {
                problem = Block::Stopped;
            }
            go
        });
        drop(file);
        if done.is_some_and(|a| a.status == 200) {
            from_internet(&to);
            return Ok(to);
        }
        // Un fichier à moitié reçu ne reste pas.
        let _ = std::fs::remove_file(&to);
        Err(problem)
    }
}

pub const JSON: &str = "application/json; charset=utf-8";
/// Une pièce jointe de 25 Mo devient un texte d'environ 34 Mo.
const BIG: usize = 48 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Trash,
    Untrash,
    Star(bool),
}

fn host(service: Service) -> Host {
    match service {
        Service::Mail => Host::Mail,
        Service::Drive => Host::Drive,
    }
}

fn put(path: &str, headers: &str, body: &[u8]) -> Option<Answer> {
    let call = Call {
        host: Host::Drive,
        verb: "PUT",
        path,
        headers,
        body,
        patience: 120_000,
    };
    web::read(&call, MAX).map(|r| r.0)
}

/// Octets déjà reçus par Google : « bytes=0-41 » en compte 42.
fn received(a: &Answer) -> Option<u64> {
    let end = a.range.as_deref()?.rsplit('-').next()?;
    Some(end.parse::<u64>().ok()? + 1)
}

/// Nouveau fichier, avec un numéro si le nom est déjà pris.
fn fresh_file(folder: &Path, name: &str) -> Option<(std::fs::File, PathBuf)> {
    let name = bridge::safe_name(name);
    let (stem, end) = match name.rsplit_once('.') {
        Some((s, e)) if !s.is_empty() => (s, format!(".{e}")),
        _ => (name.as_str(), String::new()),
    };
    (1..500).find_map(|n| {
        let to = folder.join(match n {
            1 => name.clone(),
            n => format!("{stem} ({n}){end}"),
        });
        let file = std::fs::File::create_new(&to).ok()?;
        Some((file, to))
    })
}

/// Marque le fichier comme venu d'Internet : Windows prévient alors avant de lancer un programme.
fn from_internet(path: &Path) {
    let mut mark = path.as_os_str().to_owned();
    mark.push(":Zone.Identifier");
    let _ = std::fs::write(mark, "[ZoneTransfer]\r\nZoneId=3\r\n");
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
    out.narrow = !token.full();
    let read = |host, path: &str| {
        get(host, path, &token.access_token)
            .filter(|r| r.0 == 200)
            .map(|r| r.1)
    };
    // Lu en premier : un mail arrivé pendant la lecture sera vu au relevé suivant.
    let mark = read(Host::Mail, text::PROFILE_PATH).and_then(|b| text::read_history(&b));
    let known = BOXES.lock().ok().and_then(|b| b.get(&key.email).cloned());
    match known.filter(|k| mark.as_ref() == Some(&k.0)) {
        Some((_, unread, mails)) => (out.unread, out.mails) = (Some(unread), Some(mails)),
        None => {
            out.unread = read(Host::Mail, text::INBOX_PATH).and_then(|b| text::read_unread(&b));
            let ids = read(Host::Mail, &text::list_path()).and_then(|b| text::read_list(&b));
            let one = |id: &String| text::read_mail(&read(Host::Mail, &text::mail_path(id))?);
            let mut whole = true;
            out.mails = ids.map(|ids| {
                let all: Vec<Mail> = ids.iter().filter_map(one).collect();
                whole = all.len() == ids.len();
                all
            });
            // Une lecture incomplète sera refaite.
            if let (Some(mark), Some(unread), Some(mails), true, Ok(mut boxes)) =
                (mark, out.unread, &out.mails, whole, BOXES.lock())
            {
                boxes.insert(key.email.clone(), (mark, unread, mails.clone()));
            }
        }
    }
    out.files = read(Host::Drive, &text::files_path()).and_then(|b| text::read_files(&b));
    out.folders = read(Host::Drive, &text::folders_path()).and_then(|b| text::read_files(&b));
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
    fn fichiers_recus() {
        let dir = std::env::temp_dir().join(format!("lucarne-recus-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let name =
            |p: Option<(std::fs::File, PathBuf)>| p.unwrap().1.file_name().unwrap().to_owned();
        assert_eq!(name(fresh_file(&dir, "a.txt")), "a.txt");
        assert_eq!(name(fresh_file(&dir, "a.txt")), "a (2).txt");
        assert_eq!(name(fresh_file(&dir, "..\\b")), ".._b");
        from_internet(&dir.join("a.txt"));
        let mark = std::fs::read_to_string(dir.join("a.txt:Zone.Identifier")).unwrap();
        assert!(mark.contains("ZoneId=3"));
        std::fs::remove_dir_all(dir).unwrap();
        let answer = |range: &str| Answer {
            status: 308,
            location: None,
            range: Some(range.into()),
        };
        assert_eq!(received(&answer("bytes=0-41")), Some(42));
        assert_eq!(received(&answer("x")), None);
        let s = Session::default();
        let no = s.api(
            "a",
            Service::Mail,
            "DELETE",
            "/gmail/v1/users/me/threads/1",
            (JSON, &[]),
            9,
        );
        assert_eq!(no, Err(Block::Refused));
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
