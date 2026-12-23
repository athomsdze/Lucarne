//! Ce que la barre des tâches de Windows permet : outils du système, fichiers récents, arrêt.

use crate::apps::Com;
use crate::launch;
use crate::take_string;
use crate::windows_list::Window;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use windows::Win32::Foundation::CloseHandle;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use windows::Win32::System::Power::SetSuspendState;
use windows::Win32::System::Shutdown::LockWorkStation;
use windows::Win32::System::SystemInformation::{FIRMWARE_TYPE, FirmwareTypeUefi, GetFirmwareType};
use windows::Win32::System::Threading::{OpenProcess, PROCESS_TERMINATE, TerminateProcess};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, VK_SHIFT};
use windows::Win32::UI::Shell::Common::IObjectArray;
use windows::Win32::UI::Shell::{
    ADLT_RECENT, ApplicationDocumentLists, IApplicationDocumentLists, IShellDispatch5, IShellItem,
    SIGDN_FILESYSPATH, Shell, ShellExecuteW,
};
use windows::Win32::UI::WindowsAndMessaging::{SW_HIDE, SW_SHOWNORMAL};
use windows::core::{HSTRING, IUnknown, Interface, PCWSTR, w};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tool {
    TaskManager,
    Desktop,
    TaskView,
    Run,
    Terminal,
    Files,
    Settings,
    Installed,
    Devices,
    Disks,
    Lock,
    Sleep,
    Restart,
    ShutDown,
    /// Menu bleu de Windows, comme avec Maj + Redémarrer.
    Recovery,
    /// Réglages de la carte mère.
    Firmware,
}

fn system(name: &str) -> String {
    let root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
    format!(r"{root}\System32\{name}")
}

/// Demande à l'Explorateur, comme le font les raccourcis Win+D, Win+Tab et Win+R.
fn explorer(_com: &Com, t: Tool) {
    // SAFETY: COM est actif sur ce fil ; aucune de ces demandes ne prend de pointeur.
    let _ = unsafe {
        CoCreateInstance::<_, IShellDispatch5>(&Shell, None, CLSCTX_INPROC_SERVER).and_then(|s| {
            match t {
                Tool::Desktop => s.ToggleDesktop(),
                Tool::TaskView => s.WindowSwitcher(),
                _ => s.FileRun(),
            }
        })
    };
}

pub fn start(com: &Com, t: Tool) {
    match t {
        Tool::TaskManager => launch::open(&system("Taskmgr.exe")),
        Tool::Desktop | Tool::TaskView | Tool::Run => explorer(com, t),
        Tool::Terminal => {
            let alias = std::env::var("LOCALAPPDATA").unwrap_or_default();
            let modern = format!(r"{alias}\Microsoft\WindowsApps\wt.exe");
            // Le Terminal est un lien d'application : `exists` le suivrait à tort.
            if std::fs::symlink_metadata(&modern).is_ok() {
                launch::open(&modern);
            } else {
                launch::open(&system(r"WindowsPowerShell\v1.0\powershell.exe"));
            }
        }
        Tool::Files => launch::open("shell:MyComputerFolder"),
        Tool::Settings => launch::open("ms-settings:"),
        Tool::Installed => launch::open("ms-settings:appsfeatures"),
        Tool::Devices => launch::open(&system("devmgmt.msc")),
        Tool::Disks => launch::open(&system("diskmgmt.msc")),
        Tool::Lock => {
            // SAFETY: aucun paramètre.
            let _ = unsafe { LockWorkStation() };
        }
        Tool::Sleep => {
            // La mise en veille ne rend la main qu'au réveil.
            // SAFETY: aucun pointeur.
            std::thread::spawn(|| unsafe { SetSuspendState(0, 0, 0) });
        }
        // Sans forcer : une application peut encore demander d'enregistrer.
        Tool::Restart => power(&["/r"]),
        Tool::ShutDown => power(&["/s"]),
        Tool::Recovery => power(&["/r", "/o"]),
        Tool::Firmware => {
            // Windows réserve ce choix aux administrateurs et demande l'accord lui-même. Le
            // premier essai échoue sur certaines cartes mères, d'où le second.
            let line = format!("\"{}\" /r /fw /t 0", system("shutdown.exe"));
            run_elevated(
                system("cmd.exe"),
                format!("/d /c \"{line} || {line}\""),
                false,
            );
        }
    }
}

/// Le PC sait redémarrer directement dans les réglages de sa carte mère.
pub fn has_firmware_menu() -> bool {
    let mut kind = FIRMWARE_TYPE::default();
    // SAFETY: écrit dans une variable locale.
    unsafe { GetFirmwareType(&mut kind) }.is_ok() && kind == FirmwareTypeUefi
}

fn power(how: &[&str]) {
    // Un échec laisse simplement le PC allumé.
    let _ = std::process::Command::new(system("shutdown.exe"))
        .args(how)
        .args(["/t", "0"])
        // Sans cela, une fenêtre noire clignoterait.
        .creation_flags(CREATE_NO_WINDOW)
        .spawn();
}

/// Lance ce programme avec les droits administrateur. Windows demande l'accord lui-même.
pub fn run_as_admin(path: String) {
    run_elevated(path, String::new(), true);
}

fn run_elevated(path: String, arguments: String, shown: bool) {
    // La demande de Windows bloque l'appelant : le dock doit continuer de vivre.
    std::thread::spawn(move || {
        // SAFETY: chaînes terminées par zéro, vivantes pendant l'appel.
        unsafe {
            ShellExecuteW(
                None,
                w!("runas"),
                &HSTRING::from(path),
                &HSTRING::from(arguments),
                PCWSTR::null(),
                if shown { SW_SHOWNORMAL } else { SW_HIDE },
            )
        };
    });
}

/// Arrête l'application sans lui laisser le temps d'enregistrer, comme « Fin de tâche ».
pub fn end_task(windows: &[Window]) {
    end_processes(windows.iter().map(|w| w.process()).collect());
}

pub fn end_processes(mut all: Vec<u32>) {
    all.sort_unstable();
    all.dedup();
    for pid in all {
        if pid == 0 || pid == std::process::id() {
            continue;
        }
        // SAFETY: la poignée ouverte ici est refermée ; un refus de Windows est sans effet.
        unsafe {
            if let Ok(p) = OpenProcess(PROCESS_TERMINATE, false, pid) {
                let _ = TerminateProcess(p, 1);
                let _ = CloseHandle(p);
            }
        }
    }
}

/// Fichiers ouverts récemment avec cette application, d'après Windows.
pub fn recent(_com: &Com, id: &str, most: u32) -> Vec<(String, PathBuf)> {
    // SAFETY: COM est actif sur ce fil ; chaque chaîne rendue est reprise par `take_string`.
    let list = unsafe {
        let Ok(lists) = CoCreateInstance::<_, IApplicationDocumentLists>(
            &ApplicationDocumentLists,
            None,
            CLSCTX_INPROC_SERVER,
        ) else {
            return vec![];
        };
        if lists.SetAppID(&HSTRING::from(id)).is_err() {
            return vec![];
        }
        let Ok(list) = lists.GetList::<IObjectArray>(ADLT_RECENT, most) else {
            return vec![];
        };
        list
    };
    // SAFETY: indices sous le nombre annoncé ; un élément d'un autre type est ignoré.
    let count = unsafe { list.GetCount() }.unwrap_or(0);
    (0..count.min(most))
        .filter_map(|i| {
            // SAFETY: même remarque.
            let path = unsafe {
                let item: IShellItem = list.GetAt::<IUnknown>(i).ok()?.cast().ok()?;
                take_string(item.GetDisplayName(SIGDN_FILESYSPATH).ok()?)?
            };
            let name = Path::new(&path).file_name()?.to_string_lossy().into_owned();
            Some((name, path.into()))
        })
        .collect()
}

pub fn shift() -> bool {
    // SAFETY: aucun pointeur.
    unsafe { GetKeyState(i32::from(VK_SHIFT.0)) < 0 }
}
