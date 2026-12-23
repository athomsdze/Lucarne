//! Dernières vidéos de Stream Tube, qui ne donne que leur titre à Windows.
//!
//! Lecture seule, par la bibliothèque SQLite fournie avec Windows, et seulement si
//! l'utilisateur l'a permis.

use std::ffi::{CStr, c_char, c_int, c_void};
use std::path::PathBuf;
use std::ptr::null_mut;

#[link(name = "winsqlite3", kind = "raw-dylib")]
unsafe extern "system" {
    fn sqlite3_open_v2(
        file: *const c_char,
        db: *mut *mut c_void,
        flags: c_int,
        vfs: *const c_char,
    ) -> c_int;
    fn sqlite3_busy_timeout(db: *mut c_void, ms: c_int) -> c_int;
    fn sqlite3_prepare_v2(
        db: *mut c_void,
        sql: *const c_char,
        length: c_int,
        out: *mut *mut c_void,
        tail: *mut *const c_char,
    ) -> c_int;
    fn sqlite3_step(query: *mut c_void) -> c_int;
    fn sqlite3_column_text(query: *mut c_void, column: c_int) -> *const c_char;
    fn sqlite3_finalize(query: *mut c_void) -> c_int;
    fn sqlite3_close(db: *mut c_void) -> c_int;
}

const READ_ONLY: c_int = 1;
const OK: c_int = 0;
const ROW: c_int = 100;
const RECENT: &CStr = c"SELECT json FROM history ORDER BY watched_at DESC LIMIT 30";

/// Ce programme tient l'historique lu ici.
pub fn known(source: &str) -> bool {
    let name = source.rsplit('\\').next().unwrap_or(source);
    name.eq_ignore_ascii_case("streamtube.exe")
}

/// Fiches des dernières vidéos, de la plus récente à la plus ancienne. Vide en cas d'échec.
pub fn recent() -> Vec<String> {
    let mut all = Vec::new();
    let Some(base) = std::env::var_os("APPDATA") else {
        return all;
    };
    let file = PathBuf::from(base).join(r"StreamTube\streamtube.db");
    if !file.is_file() {
        return all;
    }
    let Ok(file) = std::ffi::CString::new(file.to_string_lossy().as_bytes()) else {
        return all;
    };
    let (mut db, mut query) = (null_mut(), null_mut());
    // SAFETY: chaînes terminées par zéro et vivantes pendant les appels ; chaque texte est copié
    // avant l'étape suivante ; la requête puis la base sont fermées une fois, même après un échec
    // (SQLite accepte alors des pointeurs nuls).
    unsafe {
        if sqlite3_open_v2(file.as_ptr(), &mut db, READ_ONLY, std::ptr::null()) == OK {
            sqlite3_busy_timeout(db, 300);
            if sqlite3_prepare_v2(db, RECENT.as_ptr(), -1, &mut query, null_mut()) == OK {
                while sqlite3_step(query) == ROW {
                    let text = sqlite3_column_text(query, 0);
                    if !text.is_null() {
                        all.push(CStr::from_ptr(text).to_string_lossy().into_owned());
                    }
                }
            }
            sqlite3_finalize(query);
        }
        sqlite3_close(db);
    }
    all
}
