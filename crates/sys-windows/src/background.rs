//! Programmes encore allumés, avec ou sans fenêtre visible.

use crate::clean::processes;
use crate::windows_list::process_identity;
use std::collections::HashSet;
use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM};
use windows::Win32::System::ProcessStatus::{
    K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX2,
};
use windows::Win32::System::RemoteDesktop::ProcessIdToSessionId;
use windows::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetClassNameW, GetWindowThreadProcessId,
};
use windows::core::BOOL;

pub struct Process {
    pub pid: u32,
    pub id: Option<String>,
    pub exe: String,
    /// Mémoire propre au programme, en octets.
    pub memory: u64,
    /// Possède au moins une fenêtre, même cachée : une aide sans fenêtre n'est pas une appli.
    pub windowed: bool,
}

/// Programmes de cette session, hors composants de Windows.
pub fn processes_of_user() -> Vec<Process> {
    let me = std::process::id();
    let (mine, owners) = (session(me), owners());
    let windows = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
    let windows = format!("{}\\", windows.to_lowercase());
    processes()
        .into_iter()
        .filter(|(pid, _)| *pid != 0 && *pid != me && session(*pid) == mine)
        .filter_map(|(pid, _)| {
            let (id, exe) = process_identity(pid);
            // Un programme protégé ne se laisse pas identifier : il est laissé de côté.
            let shown = !exe.is_empty() && !exe.to_lowercase().starts_with(&windows);
            shown.then(|| Process {
                pid,
                id,
                exe,
                memory: memory(pid),
                windowed: owners.contains(&pid),
            })
        })
        .collect()
}

fn session(pid: u32) -> Option<u32> {
    let mut id = 0;
    // SAFETY: écrit dans une variable locale.
    unsafe { ProcessIdToSessionId(pid, &mut id) }.ok()?;
    Some(id)
}

fn owners() -> HashSet<u32> {
    unsafe extern "system" fn each(h: HWND, data: LPARAM) -> BOOL {
        let (mut name, mut pid) = ([0u16; 64], 0);
        // SAFETY: tampons locaux ; `data` est l'ensemble ci-dessous, vivant et non partagé.
        unsafe {
            let n = GetClassNameW(h, &mut name).max(0) as usize;
            let class = String::from_utf16_lossy(&name[..n]);
            // Fenêtres que Windows ajoute à tout programme.
            if !["IME", "MSCTFIME UI", "PseudoConsoleWindow"].contains(&class.as_str()) {
                GetWindowThreadProcessId(h, Some(&mut pid));
                (*(data.0 as *mut HashSet<u32>)).insert(pid);
            }
        }
        BOOL(1)
    }
    let mut all = HashSet::new();
    // SAFETY: l'énumération est synchrone ; le pointeur ne lui survit pas.
    let _ = unsafe { EnumWindows(Some(each), LPARAM(&raw mut all as isize)) };
    all
}

fn memory(pid: u32) -> u64 {
    let size = size_of::<PROCESS_MEMORY_COUNTERS_EX2>() as u32;
    let mut m = PROCESS_MEMORY_COUNTERS_EX2 {
        cb: size,
        ..Default::default()
    };
    // SAFETY: Windows remplit la structure dont la taille est annoncée ; la poignée est refermée.
    unsafe {
        if let Ok(p) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) {
            let _ =
                K32GetProcessMemoryInfo(p, (&raw mut m).cast::<PROCESS_MEMORY_COUNTERS>(), size);
            let _ = CloseHandle(p);
        }
    }
    m.PrivateWorkingSetSize as u64
}
