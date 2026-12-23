//! Fenêtre ordinaire dont le contenu est une page à nous, affichée par WebView2, le moteur web
//! livré avec Windows 11. La page ne va jamais sur Internet : tout passe par le programme.
//!
//! Les fonctions de WebView2 sont déclarées ici dans l'ordre publié par Microsoft (WebView2.h).
//! Celles qui ne servent pas gardent seulement leur place.
#![allow(dead_code, non_snake_case)]

use crate::process::Watched;
use crate::take_string;
use crate::windows_list::Window;
use core_portable::bridge::CLOSING;
use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicIsize, Ordering};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{DWMWA_USE_IMMERSIVE_DARK_MODE, DwmSetWindowAttribute};
use windows::Win32::Graphics::Gdi::CreateSolidBrush;
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
use windows::Win32::System::DataExchange::COPYDATASTRUCT;
use windows::Win32::System::LibraryLoader::{
    GetModuleHandleW, GetProcAddress, LOAD_WITH_ALTERED_SEARCH_PATH, LoadLibraryExW,
};
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    ASFW_ANY, AllowSetForegroundWindow, CreateWindowExW, DefWindowProcW, DestroyWindow,
    DispatchMessageW, FindWindowW, GetClientRect, GetForegroundWindow, GetMessageW, IDC_ARROW,
    IsIconic, LoadCursorW, LoadIconW, MB_ICONINFORMATION, MSG, MessageBoxW, PostMessageW,
    PostQuitMessage, RegisterClassW, SMTO_ABORTIFHUNG, SW_RESTORE, SW_SHOW, SWP_NOACTIVATE,
    SWP_NOZORDER, SendMessageTimeoutW, SetForegroundWindow, SetWindowPos, ShowWindow,
    TranslateMessage, WINDOW_EX_STYLE, WM_APP, WM_CLOSE, WM_COPYDATA, WM_DESTROY, WM_DPICHANGED,
    WM_MOVE, WM_SETFOCUS, WM_SIZE, WNDCLASSW, WS_CLIPCHILDREN, WS_OVERLAPPEDWINDOW,
};
use windows::core::{
    BOOL, Error, HRESULT, HSTRING, IUnknown, Interface, PCWSTR, PWSTR, Result, s, w,
};
use windows_core::{implement, interface};

const CLASS: PCWSTR = w!("LucarneFenetre");
const WM_POST: u32 = WM_APP + 1;
const WM_END: u32 = WM_APP + 2;
const OK: HRESULT = HRESULT(0);
const E_FAIL: HRESULT = HRESULT(0x8000_4005_u32 as i32);

#[interface("b96d755e-0319-4e92-a296-23436f46a1fc")]
unsafe trait IEnvironment: IUnknown {
    fn CreateController(&self, parent: HWND, done: *mut c_void) -> HRESULT;
}

#[interface("4d00c0d1-9434-4eb6-8078-8697a560334f")]
unsafe trait IController: IUnknown {
    fn get_IsVisible(&self) -> HRESULT;
    fn put_IsVisible(&self, on: BOOL) -> HRESULT;
    fn get_Bounds(&self) -> HRESULT;
    fn put_Bounds(&self, r: RECT) -> HRESULT;
    fn get_ZoomFactor(&self) -> HRESULT;
    fn put_ZoomFactor(&self) -> HRESULT;
    fn add_ZoomFactorChanged(&self) -> HRESULT;
    fn remove_ZoomFactorChanged(&self) -> HRESULT;
    fn SetBoundsAndZoomFactor(&self) -> HRESULT;
    fn MoveFocus(&self, reason: i32) -> HRESULT;
    fn add_MoveFocusRequested(&self) -> HRESULT;
    fn remove_MoveFocusRequested(&self) -> HRESULT;
    fn add_GotFocus(&self) -> HRESULT;
    fn remove_GotFocus(&self) -> HRESULT;
    fn add_LostFocus(&self) -> HRESULT;
    fn remove_LostFocus(&self) -> HRESULT;
    fn add_AcceleratorKeyPressed(&self) -> HRESULT;
    fn remove_AcceleratorKeyPressed(&self) -> HRESULT;
    fn get_ParentWindow(&self) -> HRESULT;
    fn put_ParentWindow(&self) -> HRESULT;
    fn NotifyParentWindowPositionChanged(&self) -> HRESULT;
    fn Close(&self) -> HRESULT;
    fn get_CoreWebView2(&self, out: *mut *mut c_void) -> HRESULT;
}

/// Alpha, rouge, vert, bleu.
#[repr(C)]
#[derive(Clone, Copy)]
struct Color([u8; 4]);

#[interface("c979903e-d4ca-4228-92eb-47ee3fa96eab")]
unsafe trait IController2: IController {
    fn get_DefaultBackgroundColor(&self) -> HRESULT;
    fn put_DefaultBackgroundColor(&self, c: Color) -> HRESULT;
}

#[interface("76eceacb-0462-4d94-ac83-423a6793775e")]
unsafe trait IView: IUnknown {
    fn get_Settings(&self, out: *mut *mut c_void) -> HRESULT;
    fn get_Source(&self) -> HRESULT;
    fn Navigate(&self) -> HRESULT;
    fn NavigateToString(&self, html: PCWSTR) -> HRESULT;
    fn add_NavigationStarting(&self, h: *mut c_void, token: *mut i64) -> HRESULT;
    fn remove_NavigationStarting(&self) -> HRESULT;
    fn add_ContentLoading(&self) -> HRESULT;
    fn remove_ContentLoading(&self) -> HRESULT;
    fn add_SourceChanged(&self) -> HRESULT;
    fn remove_SourceChanged(&self) -> HRESULT;
    fn add_HistoryChanged(&self) -> HRESULT;
    fn remove_HistoryChanged(&self) -> HRESULT;
    fn add_NavigationCompleted(&self) -> HRESULT;
    fn remove_NavigationCompleted(&self) -> HRESULT;
    fn add_FrameNavigationStarting(&self, h: *mut c_void, token: *mut i64) -> HRESULT;
    fn remove_FrameNavigationStarting(&self) -> HRESULT;
    fn add_FrameNavigationCompleted(&self) -> HRESULT;
    fn remove_FrameNavigationCompleted(&self) -> HRESULT;
    fn add_ScriptDialogOpening(&self) -> HRESULT;
    fn remove_ScriptDialogOpening(&self) -> HRESULT;
    fn add_PermissionRequested(&self) -> HRESULT;
    fn remove_PermissionRequested(&self) -> HRESULT;
    fn add_ProcessFailed(&self, h: *mut c_void, token: *mut i64) -> HRESULT;
    fn remove_ProcessFailed(&self) -> HRESULT;
    fn AddScriptToExecuteOnDocumentCreated(&self) -> HRESULT;
    fn RemoveScriptToExecuteOnDocumentCreated(&self) -> HRESULT;
    fn ExecuteScript(&self) -> HRESULT;
    fn CapturePreview(&self) -> HRESULT;
    fn Reload(&self) -> HRESULT;
    fn PostWebMessageAsJson(&self, json: PCWSTR) -> HRESULT;
    fn PostWebMessageAsString(&self) -> HRESULT;
    fn add_WebMessageReceived(&self, h: *mut c_void, token: *mut i64) -> HRESULT;
    fn remove_WebMessageReceived(&self) -> HRESULT;
    fn CallDevToolsProtocolMethod(&self) -> HRESULT;
    fn get_BrowserProcessId(&self) -> HRESULT;
    fn get_CanGoBack(&self) -> HRESULT;
    fn get_CanGoForward(&self) -> HRESULT;
    fn GoBack(&self) -> HRESULT;
    fn GoForward(&self) -> HRESULT;
    fn GetDevToolsProtocolEventReceiver(&self) -> HRESULT;
    fn Stop(&self) -> HRESULT;
    fn add_NewWindowRequested(&self, h: *mut c_void, token: *mut i64) -> HRESULT;
}

#[interface("e562e4f0-d7fa-43ac-8d71-c05150499f00")]
unsafe trait ISettings: IUnknown {
    fn get_IsScriptEnabled(&self) -> HRESULT;
    fn put_IsScriptEnabled(&self, on: BOOL) -> HRESULT;
    fn get_IsWebMessageEnabled(&self) -> HRESULT;
    fn put_IsWebMessageEnabled(&self, on: BOOL) -> HRESULT;
    fn get_AreDefaultScriptDialogsEnabled(&self) -> HRESULT;
    fn put_AreDefaultScriptDialogsEnabled(&self, on: BOOL) -> HRESULT;
    fn get_IsStatusBarEnabled(&self) -> HRESULT;
    fn put_IsStatusBarEnabled(&self, on: BOOL) -> HRESULT;
    fn get_AreDevToolsEnabled(&self) -> HRESULT;
    fn put_AreDevToolsEnabled(&self, on: BOOL) -> HRESULT;
    fn get_AreDefaultContextMenusEnabled(&self) -> HRESULT;
    fn put_AreDefaultContextMenusEnabled(&self, on: BOOL) -> HRESULT;
    fn get_AreHostObjectsAllowed(&self) -> HRESULT;
    fn put_AreHostObjectsAllowed(&self, on: BOOL) -> HRESULT;
    fn get_IsZoomControlEnabled(&self) -> HRESULT;
    fn put_IsZoomControlEnabled(&self, on: BOOL) -> HRESULT;
    fn get_IsBuiltInErrorPageEnabled(&self) -> HRESULT;
    fn put_IsBuiltInErrorPageEnabled(&self, on: BOOL) -> HRESULT;
}

#[interface("ee9a0f68-f46c-4e32-ac23-ef8cac224d2a")]
unsafe trait ISettings2: ISettings {
    fn get_UserAgent(&self) -> HRESULT;
    fn put_UserAgent(&self) -> HRESULT;
}

#[interface("fdb5ab74-af33-4854-84f0-0a631deb5eba")]
unsafe trait ISettings3: ISettings2 {
    fn get_AreBrowserAcceleratorKeysEnabled(&self) -> HRESULT;
    fn put_AreBrowserAcceleratorKeysEnabled(&self, on: BOOL) -> HRESULT;
}

#[interface("5b495469-e119-438a-9b18-7604f25f2e49")]
unsafe trait INavigation: IUnknown {
    fn get_Uri(&self, out: *mut PWSTR) -> HRESULT;
    fn get_IsUserInitiated(&self) -> HRESULT;
    fn get_IsRedirected(&self) -> HRESULT;
    fn get_RequestHeaders(&self) -> HRESULT;
    fn get_Cancel(&self) -> HRESULT;
    fn put_Cancel(&self, on: BOOL) -> HRESULT;
}

#[interface("34acb11c-fc37-4418-9132-f9c21d1eafb9")]
unsafe trait INewWindow: IUnknown {
    fn get_Uri(&self, out: *mut PWSTR) -> HRESULT;
    fn put_NewWindow(&self) -> HRESULT;
    fn get_NewWindow(&self) -> HRESULT;
    fn put_Handled(&self, on: BOOL) -> HRESULT;
}

#[interface("8155a9a4-1474-4a86-8cae-151b0fa6b8ca")]
unsafe trait IFailure: IUnknown {
    fn get_ProcessFailedKind(&self, out: *mut i32) -> HRESULT;
}

#[interface("0f99a40c-e962-4207-9e92-e3d542eff849")]
unsafe trait IMessage: IUnknown {
    fn get_Source(&self) -> HRESULT;
    fn get_WebMessageAsJson(&self, out: *mut PWSTR) -> HRESULT;
    fn TryGetWebMessageAsString(&self) -> HRESULT;
}

#[interface("06fc7ab7-c90c-4297-9389-33ca01cf6d5e")]
unsafe trait IMessage2: IMessage {
    fn get_AdditionalObjects(&self, out: *mut *mut c_void) -> HRESULT;
}

#[interface("0f36fd87-4f69-4415-98da-888f89fb9a33")]
unsafe trait IObjects: IUnknown {
    fn get_Count(&self, out: *mut u32) -> HRESULT;
    fn GetValueAtIndex(&self, i: u32, out: *mut *mut c_void) -> HRESULT;
}

#[interface("f2c19559-6bc1-4583-a757-90021be9afec")]
unsafe trait IFile: IUnknown {
    fn get_Path(&self, out: *mut PWSTR) -> HRESULT;
}

#[interface("4e8a3389-c9d8-4bd2-b6b5-124fee6cc14d")]
unsafe trait IEnvironmentDone: IUnknown {
    fn Invoke(&self, error: HRESULT, result: *mut c_void) -> HRESULT;
}

#[interface("6c4819f3-c9b7-4260-8127-c9f5bde7f68c")]
unsafe trait IControllerDone: IUnknown {
    fn Invoke(&self, error: HRESULT, result: *mut c_void) -> HRESULT;
}

#[interface("9adbe429-f36d-432b-9ddc-f8881fbd76e3")]
unsafe trait IOnNavigation: IUnknown {
    fn Invoke(&self, sender: *mut c_void, args: *mut c_void) -> HRESULT;
}

#[interface("d4c185fe-c81c-4989-97af-2d3fa7ab5651")]
unsafe trait IOnNewWindow: IUnknown {
    fn Invoke(&self, sender: *mut c_void, args: *mut c_void) -> HRESULT;
}

#[interface("79e0aea4-990b-42d9-aa1d-0fcc2e5bc7f1")]
unsafe trait IOnFailure: IUnknown {
    fn Invoke(&self, sender: *mut c_void, args: *mut c_void) -> HRESULT;
}

#[interface("57213f19-00e6-49fa-8e07-898ea01ecbd2")]
unsafe trait IOnMessage: IUnknown {
    fn Invoke(&self, sender: *mut c_void, args: *mut c_void) -> HRESULT;
}

/// Reçoit chaque message de la page, avec les fichiers qui l'accompagnent.
type Listener = Box<dyn FnMut(String, Vec<PathBuf>)>;

struct Open {
    controller: IController,
    view: IView,
}

thread_local! {
    static OPEN: RefCell<Option<Open>> = const { RefCell::new(None) };
    static LISTENER: RefCell<Option<Listener>> = const { RefCell::new(None) };
    static HTML: RefCell<String> = const { RefCell::new(String::new()) };
    static BACK: Cell<[u8; 3]> = const { Cell::new([0; 3]) };
    /// La page a déjà parlé : elle saura finir ses envois avant la fermeture.
    static READY: Cell<bool> = const { Cell::new(false) };
    static ASKED: Cell<Option<Instant>> = const { Cell::new(None) };
    static PROBLEM: Cell<Option<HRESULT>> = const { Cell::new(None) };
}

/// Fenêtre de ce programme, pour les autres fils.
static WINDOW: AtomicIsize = AtomicIsize::new(0);
static QUEUE: Mutex<VecDeque<String>> = Mutex::new(VecDeque::new());

fn window() -> HWND {
    HWND(WINDOW.load(Ordering::Relaxed) as *mut _)
}

/// Envoie un message JSON à la page, depuis n'importe quel fil.
pub fn post(json: String) {
    if let Ok(mut q) = QUEUE.lock() {
        q.push_back(json);
    }
    signal(WM_POST);
}

/// Ferme la fenêtre, depuis n'importe quel fil.
pub fn close() {
    signal(WM_END);
}

fn signal(message: u32) {
    // SAFETY: message sans pointeur ; une fenêtre disparue donne une erreur sans danger.
    let _ = unsafe { PostMessageW(Some(window()), message, WPARAM(0), LPARAM(0)) };
}

/// Lit un objet COM reçu en argument, sans en prendre la propriété.
///
/// # Safety
/// `raw` doit être nul ou un objet COM valide pendant l'appel.
unsafe fn borrowed<T: Interface>(raw: *mut c_void) -> Option<T> {
    // SAFETY: contrat ci-dessus ; `cast` compte sa propre référence.
    unsafe { IUnknown::from_raw_borrowed(&raw) }?.cast().ok()
}

/// Objet COM rendu par une fonction, dont la référence nous appartient.
///
/// # Safety
/// `get` doit suivre le contrat COM des paramètres de sortie, pour l'interface `T`.
unsafe fn given<T: Interface>(get: impl FnOnce(*mut *mut c_void) -> HRESULT) -> Result<T> {
    let mut raw = std::ptr::null_mut();
    get(&mut raw).ok()?;
    if raw.is_null() {
        return Err(Error::from_hresult(E_FAIL));
    }
    // SAFETY: contrat ci-dessus, objet non nul.
    Ok(unsafe { T::from_raw(raw) })
}

/// # Safety
/// Même contrat, pour une chaîne allouée par COM.
unsafe fn written(get: impl FnOnce(*mut PWSTR) -> HRESULT) -> Option<String> {
    let mut raw = PWSTR::null();
    get(&mut raw).ok().ok()?;
    // SAFETY: contrat ci-dessus.
    unsafe { take_string(raw) }
}

fn fail(e: HRESULT) {
    PROBLEM.set(Some(e));
    close();
}

#[implement(IEnvironmentDone)]
struct EnvironmentDone;

impl IEnvironmentDone_Impl for EnvironmentDone_Impl {
    unsafe fn Invoke(&self, error: HRESULT, result: *mut c_void) -> HRESULT {
        // SAFETY: objet fourni par WebView2 pour la durée de l'appel.
        let Some(e) = (unsafe { borrowed::<IEnvironment>(result) }) else {
            fail(if error.is_err() { error } else { E_FAIL });
            return OK;
        };
        let done: IControllerDone = ControllerDone.into();
        // SAFETY: notre propre fenêtre ; l'objet est gardé par WebView2 s'il en a besoin.
        let r = unsafe { e.CreateController(window(), done.as_raw()) };
        if r.is_err() {
            fail(r);
        }
        OK
    }
}

#[implement(IControllerDone)]
struct ControllerDone;

impl IControllerDone_Impl for ControllerDone_Impl {
    unsafe fn Invoke(&self, error: HRESULT, result: *mut c_void) -> HRESULT {
        // SAFETY: objet fourni par WebView2 pour la durée de l'appel.
        let Some(c) = (unsafe { borrowed::<IController>(result) }) else {
            fail(if error.is_err() { error } else { E_FAIL });
            return OK;
        };
        if let Err(e) = start(c) {
            fail(e.code());
        }
        OK
    }
}

/// Règle la page puis l'affiche.
fn start(controller: IController) -> Result<()> {
    let (yes, no) = (BOOL::from(true), BOOL::from(false));
    let mut token = 0;
    // SAFETY: objets COM valides, utilisés sur le fil qui les a créés ; chaînes vivantes pendant
    // les appels ; WebView2 garde une référence aux objets donnés à « add_ ».
    unsafe {
        let view: IView = given(|p| controller.get_CoreWebView2(p))?;
        let settings: ISettings3 = given::<ISettings>(|p| view.get_Settings(p))?.cast()?;
        for r in [
            settings.put_AreHostObjectsAllowed(no),
            settings.put_AreDevToolsEnabled(no),
            settings.put_IsStatusBarEnabled(no),
            settings.put_AreDefaultContextMenusEnabled(yes),
            settings.put_AreBrowserAcceleratorKeysEnabled(no),
        ] {
            r.ok()?;
        }
        let go: IOnNavigation = OnNavigation.into();
        view.add_NavigationStarting(go.as_raw(), &mut token).ok()?;
        let go: IOnNavigation = OnFrame.into();
        view.add_FrameNavigationStarting(go.as_raw(), &mut token)
            .ok()?;
        let new: IOnNewWindow = OnNewWindow.into();
        view.add_NewWindowRequested(new.as_raw(), &mut token).ok()?;
        let bad: IOnFailure = OnFailure.into();
        view.add_ProcessFailed(bad.as_raw(), &mut token).ok()?;
        let said: IOnMessage = OnMessage.into();
        view.add_WebMessageReceived(said.as_raw(), &mut token)
            .ok()?;
        if let Ok(c) = controller.cast::<IController2>() {
            let [r, g, b] = BACK.get();
            // Sans cela, un éclair blanc précède la page.
            let _ = c.put_DefaultBackgroundColor(Color([255, r, g, b]));
        }
        let html = HSTRING::from(HTML.take());
        OPEN.set(Some(Open {
            controller: controller.clone(),
            view: view.clone(),
        }));
        fit();
        if GetForegroundWindow() == window() {
            // La fenêtre a reçu le clavier avant que la page existe.
            let _ = controller.MoveFocus(0);
        }
        view.NavigateToString(PCWSTR(html.as_ptr())).ok()
    }
}

/// La page remplit la fenêtre.
fn fit() {
    OPEN.with_borrow(|o| {
        if let Some(o) = o {
            let mut r = RECT::default();
            // SAFETY: notre propre fenêtre ; objet COM valide sur ce fil.
            unsafe {
                let _ = GetClientRect(window(), &mut r);
                let _ = o.controller.put_Bounds(r);
            }
        }
    });
}

/// Seule notre page s'affiche dans la fenêtre : tout autre endroit est refusé.
#[implement(IOnNavigation)]
struct OnNavigation;

impl IOnNavigation_Impl for OnNavigation_Impl {
    unsafe fn Invoke(&self, _: *mut c_void, args: *mut c_void) -> HRESULT {
        // SAFETY: objet fourni par WebView2 pour la durée de l'appel.
        unsafe {
            if let Some(a) = borrowed::<INavigation>(args) {
                // La page elle-même arrive ainsi, une seule fois.
                let ours = written(|p| a.get_Uri(p))
                    .is_some_and(|u| u.starts_with("data:text/html") && !READY.get());
                let _ = a.put_Cancel((!ours).into());
            }
        }
        OK
    }
}

/// Le cadre d'un mail ou d'un aperçu ne montre que ce que la page y a mis.
#[implement(IOnNavigation)]
struct OnFrame;

impl IOnNavigation_Impl for OnFrame_Impl {
    unsafe fn Invoke(&self, _: *mut c_void, args: *mut c_void) -> HRESULT {
        // SAFETY: objet fourni par WebView2 pour la durée de l'appel.
        unsafe {
            if let Some(a) = borrowed::<INavigation>(args) {
                let ours = written(|p| a.get_Uri(p)).is_some_and(|u| {
                    u == "about:blank" || u == "about:srcdoc" || u.starts_with("blob:")
                        // Lecteur PDF de WebView2.
                        || u.starts_with("chrome-extension://mhjfbmdgcfjbbpaeojofohoefgiehjai/")
                });
                let _ = a.put_Cancel((!ours).into());
            }
        }
        OK
    }
}

/// Un lien cliqué dans un mail s'ouvre dans le navigateur de l'utilisateur.
#[implement(IOnNewWindow)]
struct OnNewWindow;

impl IOnNewWindow_Impl for OnNewWindow_Impl {
    unsafe fn Invoke(&self, _: *mut c_void, args: *mut c_void) -> HRESULT {
        // SAFETY: objet fourni par WebView2 pour la durée de l'appel.
        unsafe {
            if let Some(a) = borrowed::<INewWindow>(args) {
                let _ = a.put_Handled(true.into());
                if let Some(u) = written(|p| a.get_Uri(p)) {
                    crate::launch::browse(&u);
                }
            }
        }
        OK
    }
}

#[implement(IOnFailure)]
struct OnFailure;

impl IOnFailure_Impl for OnFailure_Impl {
    unsafe fn Invoke(&self, _: *mut c_void, args: *mut c_void) -> HRESULT {
        // SAFETY: objet fourni par WebView2 pour la durée de l'appel.
        unsafe {
            let mut kind = 0;
            let known = borrowed::<IFailure>(args);
            if known.is_some_and(|a| a.get_ProcessFailedKind(&mut kind).is_ok()) && kind <= 1 {
                // Le moteur ou la page s'est arrêté : une fenêtre vide ne sert à rien.
                fail(E_FAIL);
            }
        }
        OK
    }
}

#[implement(IOnMessage)]
struct OnMessage;

impl IOnMessage_Impl for OnMessage_Impl {
    unsafe fn Invoke(&self, _: *mut c_void, args: *mut c_void) -> HRESULT {
        // SAFETY: objet fourni par WebView2 pour la durée de l'appel.
        let (text, files) = unsafe {
            let Some(a) = borrowed::<IMessage>(args) else {
                return OK;
            };
            let Some(text) = written(|p| a.get_WebMessageAsJson(p)) else {
                return OK;
            };
            (text, a.cast::<IMessage2>().map(|a| paths(&a)))
        };
        if !READY.replace(true) {
            signal(WM_POST);
        }
        // Sorti le temps de l'appel : le programme peut répondre aussitôt.
        if let Some(mut f) = LISTENER.take() {
            f(text, files.unwrap_or_default());
            LISTENER.set(Some(f));
        }
        OK
    }
}

/// Chemins des fichiers joints au message.
fn paths(a: &IMessage2) -> Vec<PathBuf> {
    let mut out = vec![];
    // SAFETY: objets COM valides pendant l'appel.
    unsafe {
        let Ok(all) = given::<IObjects>(|p| a.get_AdditionalObjects(p)) else {
            return out;
        };
        let mut n = 0;
        let _ = all.get_Count(&mut n);
        for i in 0..n {
            let one = given::<IUnknown>(|p| all.GetValueAtIndex(i, p));
            let file = one.and_then(|o| o.cast::<IFile>());
            out.extend(
                file.ok()
                    .and_then(|f| written(|p| f.get_Path(p)))
                    .map(PathBuf::from),
            );
        }
    }
    out
}

unsafe extern "system" fn proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_SIZE => fit(),
        WM_MOVE => OPEN.with_borrow(|o| {
            if let Some(o) = o {
                // SAFETY: objet COM valide sur ce fil.
                let _ = unsafe { o.controller.NotifyParentWindowPositionChanged() };
            }
        }),
        WM_SETFOCUS => OPEN.with_borrow(|o| {
            if let Some(o) = o {
                // SAFETY: même remarque.
                let _ = unsafe { o.controller.MoveFocus(0) };
            }
        }),
        WM_DPICHANGED => {
            // SAFETY: Windows fournit la nouvelle place de la fenêtre pour ce message.
            unsafe {
                let r = &*(lp.0 as *const RECT);
                let (wide, tall) = (r.right - r.left, r.bottom - r.top);
                let flags = SWP_NOZORDER | SWP_NOACTIVATE;
                let _ = SetWindowPos(h, None, r.left, r.top, wide, tall, flags);
            }
        }
        // Rien ne part avant que la page écoute.
        WM_POST if READY.get() => {
            let all = QUEUE.lock().map(|mut q| std::mem::take(&mut *q));
            OPEN.with_borrow(|o| {
                for json in all.unwrap_or_default() {
                    if let Some(o) = o {
                        let json = HSTRING::from(json);
                        // SAFETY: chaîne vivante pendant l'appel ; objet valide sur ce fil.
                        let _ = unsafe { o.view.PostWebMessageAsJson(PCWSTR(json.as_ptr())) };
                    }
                }
            });
        }
        WM_COPYDATA => {
            // SAFETY: Windows copie les données de l'autre programme pour la durée du message.
            let text = unsafe {
                let c = &*(lp.0 as *const COPYDATASTRUCT);
                let size = (c.cbData as usize).min(1 << 20);
                if c.lpData.is_null() {
                    return LRESULT(0);
                }
                String::from_utf8_lossy(std::slice::from_raw_parts(c.lpData.cast(), size))
                    .into_owned()
            };
            show(h);
            if let Some(mut f) = LISTENER.take() {
                // Un tableau : la page, elle, n'envoie que des objets.
                f(format!("[{text}]"), vec![]);
                LISTENER.set(Some(f));
            }
            return LRESULT(1);
        }
        WM_CLOSE => {
            let stuck = ASKED
                .get()
                .is_some_and(|t| t.elapsed() > Duration::from_secs(15));
            if !READY.get() || stuck {
                close();
            } else {
                ASKED.set(ASKED.get().or(Some(Instant::now())));
                post(CLOSING.into());
            }
        }
        WM_END => {
            if let Some(o) = OPEN.take() {
                // SAFETY: objet COM valide sur ce fil, fermé une seule fois.
                let _ = unsafe { o.controller.Close() };
            }
            // SAFETY: notre propre fenêtre.
            let _ = unsafe { DestroyWindow(h) };
        }
        WM_DESTROY => {
            // SAFETY: termine la boucle de messages de ce fil.
            unsafe { PostQuitMessage(0) };
        }
        // SAFETY: paramètres transmis tels quels à Windows.
        _ => return unsafe { DefWindowProcW(h, msg, wp, lp) },
    }
    LRESULT(0)
}

/// L'utilisateur a finalement gardé la fenêtre ouverte.
pub fn stay() {
    ASKED.set(None);
}

fn show(h: HWND) {
    // SAFETY: fenêtre de Lucarne ; un refus de Windows est sans danger.
    unsafe {
        if IsIconic(h).as_bool() {
            let _ = ShowWindow(h, SW_RESTORE);
        }
        let _ = SetForegroundWindow(h);
    }
}

/// Moteur installé avec Windows. Son emplacement est tenu à jour par Microsoft.
fn engine() -> Option<PathBuf> {
    let read = |root: HKEY, key: PCWSTR| {
        let mut room = [0u16; 520];
        let mut size = size_of_val(&room) as u32;
        // SAFETY: tampon et taille en octets correspondants ; noms constants.
        unsafe {
            RegGetValueW(
                root,
                key,
                w!("EBWebView"),
                RRF_RT_REG_SZ,
                None,
                Some(room.as_mut_ptr().cast()),
                Some(&mut size),
            )
        }
        .ok()
        .ok()?;
        let n = room.iter().position(|c| *c == 0)?;
        let path = Path::new(&String::from_utf16(&room[..n]).ok()?)
            .join(r"EBWebView\x64\EmbeddedBrowserWebView.dll");
        (path.is_absolute() && path.is_file()).then_some(path)
    };
    read(
        HKEY_LOCAL_MACHINE,
        w!(
            r"SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\ClientState\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}"
        ),
    )
    .or_else(|| {
        read(
            HKEY_CURRENT_USER,
            w!(
                r"SOFTWARE\Microsoft\EdgeUpdate\ClientState\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}"
            ),
        )
    })
}

type Create = unsafe extern "system" fn(bool, i32, PCWSTR, *mut c_void, *mut c_void) -> HRESULT;

fn launch_engine(data: &Path) -> Result<()> {
    let path = engine().ok_or_else(|| Error::from_hresult(E_FAIL))?;
    // SAFETY: programme de Microsoft, à l'emplacement donné par Windows ; la fonction a cette
    // forme dans toutes les versions, c'est elle qu'appelle le chargeur officiel.
    unsafe {
        let module = LoadLibraryExW(
            &HSTRING::from(path.as_os_str()),
            None,
            LOAD_WITH_ALTERED_SEARCH_PATH,
        )?;
        let f = GetProcAddress(module, s!("CreateWebViewEnvironmentWithOptionsInternal"))
            .ok_or_else(Error::from_thread)?;
        let create: Create = std::mem::transmute(f);
        let done: IEnvironmentDone = EnvironmentDone.into();
        let data = HSTRING::from(data.as_os_str());
        create(
            true,
            0,
            PCWSTR(data.as_ptr()),
            std::ptr::null_mut(),
            done.as_raw(),
        )
        .ok()
    }
}

pub struct Look<'a> {
    pub title: &'a str,
    pub light: bool,
    pub back: [u8; 3],
    /// Gauche, haut, largeur et hauteur en pixels.
    pub place: [i32; 4],
}

/// Montre la page et ne revient qu'à la fermeture.
pub fn run(look: &Look, html: String, data: &Path, listener: Listener) -> Result<()> {
    HTML.set(html);
    LISTENER.set(Some(listener));
    BACK.set(look.back);
    // SAFETY: classe et fenêtre utilisent `proc`, valide pendant toute la vie du programme ; les
    // messages sont lus sur le fil qui a créé la fenêtre.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let instance = GetModuleHandleW(None)?.into();
        let [r, g, b] = look.back.map(u32::from);
        let class = WNDCLASSW {
            lpfnWndProc: Some(proc),
            hInstance: instance,
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            hIcon: LoadIconW(Some(instance), PCWSTR(std::ptr::without_provenance(1)))
                .unwrap_or_default(),
            hbrBackground: CreateSolidBrush(COLORREF(r | g << 8 | b << 16)),
            lpszClassName: CLASS,
            ..Default::default()
        };
        RegisterClassW(&class);
        let [x, y, w, h] = look.place;
        let hwnd = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            CLASS,
            &HSTRING::from(look.title),
            WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
            x,
            y,
            w,
            h,
            None,
            None,
            Some(instance),
            None,
        )?;
        WINDOW.store(hwnd.0 as isize, Ordering::Relaxed);
        let dark = BOOL::from(!look.light);
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            (&raw const dark).cast(),
            size_of::<BOOL>() as u32,
        );
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetForegroundWindow(hwnd);
        launch_engine(data)?;
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&m);
            DispatchMessageW(&m);
        }
    }
    match PROBLEM.get() {
        Some(e) => Err(Error::from_hresult(e)),
        None => Ok(()),
    }
}

fn find(title: Option<&str>) -> Option<HWND> {
    let title = title.map(HSTRING::from);
    let title = title
        .as_ref()
        .map_or(PCWSTR::null(), |t| PCWSTR(t.as_ptr()));
    // SAFETY: chaînes vivantes pendant l'appel.
    unsafe { FindWindowW(CLASS, title) }.ok()
}

/// Une fenêtre déjà ouverte reçoit la demande. `false` : il n'y en a pas.
pub fn hand_over(title: &str, text: &str) -> bool {
    // SAFETY: données vivantes pendant l'envoi, qui attend la réponse.
    unsafe {
        // Le programme cliqué laisse la fenêtre passer devant.
        let _ = AllowSetForegroundWindow(ASFW_ANY);
        let Some(h) = find(Some(title)) else {
            return false;
        };
        let data = COPYDATASTRUCT {
            dwData: 0,
            cbData: text.len() as u32,
            lpData: text.as_ptr().cast_mut().cast(),
        };
        let lp = LPARAM((&raw const data) as isize);
        // Une fenêtre figée ne doit pas figer Lucarne.
        let mut done = 0;
        let flags = SMTO_ABORTIFHUNG;
        SendMessageTimeoutW(h, WM_COPYDATA, WPARAM(0), lp, flags, 3000, Some(&mut done));
        done == 1
    }
}

pub fn any_open() -> bool {
    find(None).is_some()
}

/// Demande aux fenêtres ouvertes de se fermer, et attend leur fin. Pour la désinstallation.
pub fn close_all(ms: u32) {
    for _ in 0..4 {
        let Some(h) = find(None) else { return };
        let watched = Watched::open(Window::from_raw(h).process());
        // SAFETY: message sans pointeur.
        let _ = unsafe { PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0)) };
        if let Ok(w) = watched {
            w.wait_for(ms);
        }
    }
}

/// Message simple, quand la page elle-même ne peut pas s'afficher.
pub fn alert(title: &str, text: &str) {
    // SAFETY: chaînes vivantes pendant l'appel.
    unsafe {
        MessageBoxW(
            None,
            &HSTRING::from(text),
            &HSTRING::from(title),
            MB_ICONINFORMATION,
        )
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn moteur_present_et_places_respectees() {
        // Position de quelques fonctions dans la table publiée par Microsoft.
        let at = |a: usize| a / size_of::<usize>();
        assert_eq!(
            at(std::mem::offset_of!(IController_Vtbl, get_CoreWebView2)),
            25
        );
        assert_eq!(
            at(std::mem::offset_of!(IView_Vtbl, PostWebMessageAsJson)),
            32
        );
        assert_eq!(
            at(std::mem::offset_of!(IView_Vtbl, add_NewWindowRequested)),
            44
        );
        assert!(engine().is_some());
    }
}
