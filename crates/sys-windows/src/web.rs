//! Les seuls accès réseau du programme, en HTTPS, par la pile de Windows : Open-Meteo, les mises à
//! jour sur GitHub, Google pour les comptes ajoutés, et les miniatures de YouTube si l'utilisateur les a permises.

use windows::Win32::Networking::WinHttp::{
    WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_FLAG_SECURE, WINHTTP_OPTION_REDIRECT_POLICY,
    WINHTTP_OPTION_REDIRECT_POLICY_DISALLOW_HTTPS_TO_HTTP, WINHTTP_OPTION_REDIRECT_POLICY_NEVER,
    WINHTTP_QUERY_FLAG_NUMBER, WINHTTP_QUERY_STATUS_CODE, WinHttpCloseHandle, WinHttpConnect,
    WinHttpOpen, WinHttpOpenRequest, WinHttpQueryHeaders, WinHttpReadData, WinHttpReceiveResponse,
    WinHttpSendRequest, WinHttpSetOption, WinHttpSetTimeouts,
};
use windows::core::{HSTRING, PCWSTR, w};

/// Liste fermée : aucun autre serveur ne peut être contacté.
#[derive(Debug, Clone, Copy)]
pub enum Host {
    Cities,
    Forecast,
    Covers,
    Updates,
    /// Clés d'accès de Google, titres des mails et noms des fichiers.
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
    header: &str,
    body: Option<&str>,
) -> Option<(u32, Vec<u8>)> {
    // GitHub range ses fichiers sur un autre serveur : lui seul peut y renvoyer, toujours en HTTPS.
    // Ce qui en vient n'est utilisé qu'avec notre signature.
    let policy = match host {
        Host::Updates => WINHTTP_OPTION_REDIRECT_POLICY_DISALLOW_HTTPS_TO_HTTP,
        _ => WINHTTP_OPTION_REDIRECT_POLICY_NEVER,
    };
    let host = match host {
        Host::Cities => w!("geocoding-api.open-meteo.com"),
        Host::Forecast => w!("api.open-meteo.com"),
        Host::Covers => w!("i.ytimg.com"),
        Host::Updates => w!("github.com"),
        Host::Tokens => w!("oauth2.googleapis.com"),
        Host::Mail => w!("gmail.googleapis.com"),
        Host::Drive => w!("www.googleapis.com"),
    };
    let verb = if body.is_some() {
        w!("POST")
    } else {
        w!("GET")
    };
    let header: Vec<u16> = header.encode_utf16().collect();
    let header = (!header.is_empty()).then_some(header.as_slice());
    let size = body.map_or(0, str::len) as u32;
    // SAFETY: chaînes et corps vivants pendant les appels ; poignées fermées dans l'ordre inverse ;
    // chaque lecture est bornée par la taille du tampon.
    unsafe {
        let session = Handle::new(WinHttpOpen(
            w!("Lucarne/1.0"),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            PCWSTR::null(),
            PCWSTR::null(),
            0,
        ))?;
        WinHttpSetTimeouts(session.0, 5000, 5000, 5000, 8000).ok()?;
        let server = Handle::new(WinHttpConnect(session.0, host, 443, 0))?;
        let request = Handle::new(WinHttpOpenRequest(
            server.0,
            verb,
            &HSTRING::from(path),
            PCWSTR::null(),
            PCWSTR::null(),
            std::ptr::null(),
            WINHTTP_FLAG_SECURE,
        ))?;
        let policy = policy.to_le_bytes();
        WinHttpSetOption(
            Some(request.0),
            WINHTTP_OPTION_REDIRECT_POLICY,
            Some(&policy),
        )
        .ok()?;
        let body = body.map(|b| b.as_ptr().cast());
        WinHttpSendRequest(request.0, header, body, size, size, 0).ok()?;
        WinHttpReceiveResponse(request.0, std::ptr::null_mut()).ok()?;
        let (mut status, mut size) = (0u32, 4u32);
        WinHttpQueryHeaders(
            request.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            PCWSTR::null(),
            Some((&raw mut status).cast()),
            &mut size,
            std::ptr::null_mut(),
        )
        .ok()?;
        let mut out = Vec::new();
        let mut part = [0u8; 8192];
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
                return Some((status, out));
            }
            out.extend_from_slice(&part[..n as usize]);
            if out.len() > max {
                return None;
            }
        }
    }
}
