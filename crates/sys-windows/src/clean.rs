//! Ce que le nettoyage demande à Windows : dossiers, programmes ouverts et corbeille.

use core_portable::clean::Roots;
use std::path::PathBuf;
use windows::Win32::Foundation::{CloseHandle, ERROR_SUCCESS};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_SZ, RegGetValueW};
use windows::Win32::UI::Shell::{
    SHERB_NOCONFIRMATION, SHERB_NOPROGRESSUI, SHERB_NOSOUND, SHEmptyRecycleBinW, SHQUERYRBINFO,
    SHQueryRecycleBinW,
};
use windows::core::{PCWSTR, w};

pub fn roots() -> Roots {
    let dir = |name: &str| std::env::var_os(name).map_or_else(PathBuf::new, PathBuf::from);
    let profile = dir("USERPROFILE");
    Roots {
        temp: std::env::temp_dir(),
        local: dir("LOCALAPPDATA"),
        low: profile.join(r"AppData\LocalLow"),
        roaming: dir("APPDATA"),
        steam: steam(),
    }
}

fn steam() -> Option<PathBuf> {
    let mut buffer = [0u16; 512];
    let mut size = size_of_val(&buffer) as u32;
    // SAFETY: tampon local, taille annoncée en octets.
    let code = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Valve\\Steam"),
            w!("SteamPath"),
            RRF_RT_REG_SZ,
            None,
            Some(buffer.as_mut_ptr().cast()),
            Some(&mut size),
        )
    };
    let end = buffer.iter().position(|c| *c == 0)?;
    let path = String::from_utf16_lossy(&buffer[..end]).replace('/', "\\");
    (code == ERROR_SUCCESS && end > 0).then(|| path.into())
}

/// Noms des programmes en cours, en minuscules. Rien n'est gardé ensuite.
pub fn running() -> Vec<String> {
    processes().into_iter().map(|p| p.1).collect()
}

/// Numéro et nom de fichier de chaque programme allumé.
pub(crate) fn processes() -> Vec<(u32, String)> {
    let mut all = Vec::new();
    // SAFETY: structure locale dont la taille est annoncée ; la poignée est fermée une fois.
    unsafe {
        let Ok(list) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
            return all;
        };
        let mut p = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut more = Process32FirstW(list, &mut p).is_ok();
        while more {
            let name = &p.szExeFile;
            let end = name.iter().position(|c| *c == 0).unwrap_or(name.len());
            let name = String::from_utf16_lossy(&name[..end]).to_lowercase();
            all.push((p.th32ProcessID, name));
            more = Process32NextW(list, &mut p).is_ok();
        }
        let _ = CloseHandle(list);
    }
    all
}

/// Octets et éléments dans la corbeille, tous disques confondus.
pub fn bin() -> (u64, u64) {
    let mut info = SHQUERYRBINFO {
        cbSize: size_of::<SHQUERYRBINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: structure locale dont la taille est annoncée.
    let read = unsafe { SHQueryRecycleBinW(PCWSTR::null(), &mut info) };
    let get = |v: i64| u64::try_from(v).unwrap_or(0);
    let (size, count) = (info.i64Size, info.i64NumItems);
    read.map_or((0, 0), |()| (get(size), get(count)))
}

/// Vide la corbeille. Seulement après la confirmation de l'utilisateur.
pub fn empty_bin() -> bool {
    let quiet = SHERB_NOCONFIRMATION | SHERB_NOPROGRESSUI | SHERB_NOSOUND;
    // SAFETY: aucun pointeur ; la confirmation a déjà eu lieu dans le widget.
    unsafe { SHEmptyRecycleBinW(None, PCWSTR::null(), quiet) }.is_ok()
}
