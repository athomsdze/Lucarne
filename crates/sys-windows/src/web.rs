//! Les seuls accès réseau du programme, en HTTPS, par la pile de Windows : Open-Meteo, les mises à
//! jour sur GitHub, Google pour les comptes ajoutés, et les miniatures de YouTube si l'utilisateur les a permises.

use std::sync::OnceLock;
use windows::Win32::Networking::WinHttp::{
    WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_FLAG_SECURE, WINHTTP_OPTION_REDIRECT_POLICY,
    WINHTTP_OPTION_REDIRECT_POLICY_DISALLOW_HTTPS_TO_HTTP, WINHTTP_OPTION_REDIRECT_POLICY_NEVER,
    WINHTTP_QUERY_FLAG_NUMBER, WINHTTP_QUERY_LOCATION, WINHTTP_QUERY_RANGE,
    WINHTTP_QUERY_STATUS_CODE, WinHttpCloseHandle, WinHttpConnect, WinHttpOpen, WinHttpOpenRequest,
    WinHttpQueryHeaders, WinHttpReadData, WinHttpReceiveResponse, WinHttpSendRequest,
    WinHttpSetOption, WinHttpSetTimeouts,
};
use windows::core::{HSTRING, PCWSTR, w};

/// Liste fermée : aucun autre serveur ne peut être contacté.
#[derive(Debug, Clone, Copy)]
pub enum Host {
    Cities,
    Forecast,
    Covers,
    Updates,
    /// Clés d'accès de Google, mails et fichiers.
    Tokens,
    Mail,
    Drive,
}

const MAX_BYTES: usize = 256 * 1024;

struct Handle(*mut core::ffi::c_void);

impl Handle {
    fn new(h: *mut core::ffi::c_void) -> Option<Self> {
        (!h.is_null()).then_some(Self(h))
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: poignée non nulle, fermée une seule fois.
        let _ = unsafe { WinHttpCloseHandle(self.0) };
    }
}

/// Bloque jusqu'à la réponse : à appeler hors du fil d'affichage.
pub fn get(host: Host, path: &str) -> Option<Vec<u8>> {
    get_limited(host, path, MAX_BYTES)
}

pub fn get_limited(host: Host, path: &str, max: usize) -> Option<Vec<u8>> {
    send(host, path, max, "", None)
        .filter(|r| r.0 == 200)
        .map(|r| r.1)
}

/// Rend le code et le corps de la réponse. Un `body` fait un envoi « POST ».
pub fn send(
    host: Host,
    path: &str,
    max: usize,
    headers: &str,
    body: Option<&str>,
) -> Option<(u32, Vec<u8>)> {
    let call = Call {
        host,
        verb: if body.is_some() { "POST" } else { "GET" },
        path,
        headers,
        body: body.unwrap_or("").as_bytes(),
        patience: 8000,
    };
    read(&call, max).map(|r| (r.0.status, r.1))
}

pub struct Call<'a> {
    pub host: Host,
    pub verb: &'a str,
    pub path: &'a str,
    /// Séparés par « \r\n ».
    pub headers: &'a str,
    pub body: &'a [u8],
    /// Attente la plus longue d'une réponse, en millisecondes.
    pub patience: i32,
}

pub struct Answer {
    pub status: u32,
    /// Adresse donnée par Google pour envoyer un fichier par morceaux.
    pub location: Option<String>,
    /// Partie du fichier déjà reçue par Google.
    pub range: Option<String>,
}

pub fn read(call: &Call, max: usize) -> Option<(Answer, Vec<u8>)> {
    let mut out = Vec::new();
    let answer = stream(call, &mut |_, part| {
        out.extend_from_slice(part);
        out.len() <= max
    })?;
    Some((answer, out))
}

// SAFETY: WinHTTP accepte qu'une même session serve à plusieurs fils.
unsafe impl Send for Handle {}
// SAFETY: même remarque.
unsafe impl Sync for Handle {}

/// Une seule session : les connexions déjà ouvertes resservent.
fn session() -> Option<&'static Handle> {
    static SESSION: OnceLock<Option<Handle>> = OnceLock::new();
    let open = || {
        // SAFETY: chaîne constante ; la session vit autant que le programme.
        Handle::new(unsafe {
            WinHttpOpen(
                w!("Lucarne/1.0"),
                WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
                PCWSTR::null(),
                PCWSTR::null(),
                0,
            )
        })
    };
    SESSION.get_or_init(open).as_ref()
}

/// Donne la réponse morceau par morceau, avec son code. `sink` rend `false` pour arrêter.
pub fn stream(call: &Call, sink: &mut dyn FnMut(u32, &[u8]) -> bool) -> Option<Answer> {
    // GitHub range ses fichiers sur un autre serveur : lui seul peut y renvoyer, toujours en HTTPS.
    // Ce qui en vient n'est utilisé qu'avec notre signature.
    let policy = match call.host {
        Host::Updates => WINHTTP_OPTION_REDIRECT_POLICY_DISALLOW_HTTPS_TO_HTTP,
        _ => WINHTTP_OPTION_REDIRECT_POLICY_NEVER,
    };
    let host = match call.host {
        Host::Cities => w!("geocoding-api.open-meteo.com"),
        Host::Forecast => w!("api.open-meteo.com"),
        Host::Covers => w!("i.ytimg.com"),
        Host::Updates => w!("github.com"),
        Host::Tokens => w!("oauth2.googleapis.com"),
        Host::Mail => w!("gmail.googleapis.com"),
        Host::Drive => w!("www.googleapis.com"),
    };
    let headers: Vec<u16> = call.headers.encode_utf16().collect();
    let headers = (!headers.is_empty()).then_some(headers.as_slice());
    let size = u32::try_from(call.body.len()).ok()?;
    // SAFETY: chaînes et corps vivants pendant les appels ; poignées fermées dans l'ordre inverse ;
    // chaque lecture est bornée par la taille du tampon.
    unsafe {
        let server = Handle::new(WinHttpConnect(session()?.0, host, 443, 0))?;
        let request = Handle::new(WinHttpOpenRequest(
            server.0,
            &HSTRING::from(call.verb),
            &HSTRING::from(call.path),
            PCWSTR::null(),
            PCWSTR::null(),
            std::ptr::null(),
            WINHTTP_FLAG_SECURE,
        ))?;
        WinHttpSetTimeouts(request.0, 5000, 5000, call.patience, call.patience).ok()?;
        let policy = policy.to_le_bytes();
        WinHttpSetOption(
            Some(request.0),
            WINHTTP_OPTION_REDIRECT_POLICY,
            Some(&policy),
        )
        .ok()?;
        let body = (size > 0).then(|| call.body.as_ptr().cast());
        WinHttpSendRequest(request.0, headers, body, size, size, 0).ok()?;
        WinHttpReceiveResponse(request.0, std::ptr::null_mut()).ok()?;
        let (mut status, mut four) = (0u32, 4u32);
        WinHttpQueryHeaders(
            request.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            PCWSTR::null(),
            Some((&raw mut status).cast()),
            &mut four,
            std::ptr::null_mut(),
        )
        .ok()?;
        let text = |which: u32| {
            let mut room = [0u16; 2048];
            let mut size = size_of_val(&room) as u32;
            WinHttpQueryHeaders(
                request.0,
                which,
                PCWSTR::null(),
                Some(room.as_mut_ptr().cast()),
                &mut size,
                std::ptr::null_mut(),
            )
            .ok()?;
            String::from_utf16(room.get(..size as usize / 2)?).ok()
        };
        let answer = Answer {
            status,
            location: text(WINHTTP_QUERY_LOCATION),
            range: text(WINHTTP_QUERY_RANGE),
        };
        let mut part = vec![0u8; 64 * 1024];
        loop {
            let mut n = 0;
            WinHttpReadData(
                request.0,
                part.as_mut_ptr().cast(),
                part.len() as u32,
                &mut n,
            )
            .ok()?;
            if n == 0 {
                return Some(answer);
            }
            if !sink(status, &part[..n as usize]) {
                return None;
            }
        }
    }
}
