//! Raccourcis, liste des applications installées et fermeture propre, pour l'installateur.

use crate::apps::Com;
use crate::clean::processes;
use crate::process::Watched;
use crate::take_string;
use crate::windows_list::{Window, process_identity};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, IPersistFile};
use windows::Win32::System::Registry::{
    HKEY_CURRENT_USER, REG_DWORD, REG_SZ, RegDeleteTreeW, RegSetKeyValueW,
};
use windows::Win32::UI::Shell::{
    FOLDERID_Desktop, FOLDERID_Programs, IShellLinkW, KF_FLAG_DEFAULT, SHGetKnownFolderPath,
    ShellLink,
};
use windows::Win32::UI::WindowsAndMessaging::{FindWindowW, PostMessageW, WM_CLOSE};
use windows::core::{HSTRING, Interface, PCWSTR, Result, w};

const ENTRY: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\Lucarne");
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Lucarne n'a pas voulu se fermer à temps.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StillOpen;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    StartMenu,
    Desktop,
}

fn link(place: Place) -> Option<PathBuf> {
    let folder = match place {
        Place::StartMenu => &FOLDERID_Programs,
        Place::Desktop => &FOLDERID_Desktop,
    };
    // SAFETY: la chaîne rendue nous appartient et est libérée après copie.
    let path = unsafe { take_string(SHGetKnownFolderPath(folder, KF_FLAG_DEFAULT, None).ok()?) }?;
    Some(PathBuf::from(path).join("Lucarne.lnk"))
}

pub fn has_link(place: Place) -> bool {
    link(place).is_some_and(|p| p.exists())
}

pub fn add_link(_com: &Com, place: Place, target: &Path) -> Result<()> {
    let Some(path) = link(place) else {
        return Ok(());
    };
    let folder = target.parent().unwrap_or(target);
    // SAFETY: COM est actif ; les chaînes vivent pendant chaque appel.
    unsafe {
        let l: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        l.SetPath(&HSTRING::from(target.as_os_str()))?;
        l.SetWorkingDirectory(&HSTRING::from(folder.as_os_str()))?;
        l.SetDescription(w!("Dock, barre et widgets"))?;
        l.cast::<IPersistFile>()?
            .Save(&HSTRING::from(path.as_os_str()), true)
    }
}

pub fn remove_link(place: Place) {
    if let Some(p) = link(place) {
        // Absent : il n'y a rien à retirer.
        let _ = std::fs::remove_file(p);
    }
}

/// Fait apparaître Lucarne dans Paramètres > Applications.
pub fn register(folder: &Path, exe: &Path, remover: &Path, version: &str, size: u64) -> bool {
    let (exe, remover) = (exe.display(), remover.display());
    let texts = [
        ("DisplayName", "Lucarne".to_owned()),
        ("DisplayVersion", version.to_owned()),
        ("DisplayIcon", exe.to_string()),
        ("InstallLocation", folder.display().to_string()),
        ("UninstallString", format!("\"{remover}\" --uninstall")),
        (
            "QuietUninstallString",
            format!("\"{remover}\" --uninstall --quiet"),
        ),
    ];
    let numbers = [
        ("NoModify", 1),
        ("NoRepair", 1),
        ("EstimatedSize", (size / 1024) as u32),
    ];
    let mut ok = true;
    for (name, text) in texts {
        let wide: Vec<u16> = text.encode_utf16().chain([0]).collect();
        let bytes: Vec<u8> = wide.iter().flat_map(|c| c.to_le_bytes()).collect();
        ok &= put(name, REG_SZ.0, &bytes);
    }
    for (name, n) in numbers {
        ok &= put(name, REG_DWORD.0, &n.to_le_bytes());
    }
    ok
}

fn put(name: &str, kind: u32, bytes: &[u8]) -> bool {
    // SAFETY: le tampon et sa taille en octets correspondent ; les noms finissent par zéro.
    unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            ENTRY,
            &HSTRING::from(name),
            kind,
            Some(bytes.as_ptr().cast()),
            bytes.len() as u32,
        )
    }
    .is_ok()
}

pub fn unregister() {
    // SAFETY: nom constant ; seule la fiche de Lucarne est retirée.
    let _ = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, ENTRY) };
}

/// Ferme Lucarne comme le ferait son menu : il enregistre ses réglages et rétablit Windows.
/// Rend le programme qui tournait.
pub fn close_running(ms: u32) -> std::result::Result<Option<PathBuf>, StillOpen> {
    // SAFETY: noms constants ; message sans pointeur, qui tolère une fenêtre disparue.
    let Ok(h) = (unsafe { FindWindowW(w!("LucarneDock"), None) }) else {
        return Ok(None);
    };
    let pid = Window::from_raw(h).process();
    let exe = process_identity(pid).1;
    let watched = Watched::open(pid);
    // SAFETY: même remarque.
    let asked = unsafe { PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0)) };
    if asked.is_err() && watched.as_ref().is_ok_and(|w| !w.wait_for(0)) {
        // Il tourne en administrateur et ne nous écoute pas : inutile d'attendre.
        return Err(StillOpen);
    }
    match watched {
        Ok(w) if !w.wait_for(ms) => Err(StillOpen),
        _ => Ok((!exe.is_empty()).then(|| exe.into())),
    }
}

/// Attend la fin de chaque programme lancé depuis le fichier `exe`. `false` s'il en reste un.
pub fn wait_for_exit(exe: &Path, ms: u32) -> bool {
    let wanted = exe.display().to_string().to_lowercase();
    let name = exe.file_name().map(|n| n.to_string_lossy().to_lowercase());
    processes()
        .into_iter()
        .filter(|(pid, n)| {
            Some(n) == name.as_ref() && process_identity(*pid).1.to_lowercase() == wanted
        })
        .all(|(pid, _)| Watched::open(pid).map_or(true, |w| w.wait_for(ms)))
}

/// Efface `file` juste après la fin de ce programme : un programme ouvert ne peut pas
/// s'effacer lui-même.
pub fn erase_later(file: &Path) {
    let root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
    let text = file.display().to_string();
    // Ces signes auraient un sens particulier pour l'invite de commandes.
    if text.contains(['"', '%', '^', '&']) {
        return;
    }
    let line = format!("/d /c \"ping -n 3 127.0.0.1 >nul & del \"{text}\"\"");
    let _ = std::process::Command::new(format!(r"{root}\System32\cmd.exe"))
        .raw_arg(line)
        .current_dir(root)
        .creation_flags(CREATE_NO_WINDOW)
        .spawn();
}
