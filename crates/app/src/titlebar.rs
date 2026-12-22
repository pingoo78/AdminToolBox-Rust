// This file is part of AdminToolBox.
// Copyright (C) 2026 Alexandre ARMENIAN
//
// AdminToolBox is free software: you can redistribute it and/or modify it under the terms of
// the GNU General Public License as published by the Free Software Foundation, either version 3
// of the License, or (at your option) any later version.
//
// AdminToolBox is distributed in the hope that it will be useful, but WITHOUT ANY WARRANTY;
// without even the implied warranty of MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.
// See the GNU General Public License for more details.
//
// You should have received a copy of the GNU General Public License along with this program.
// If not, see <https://www.gnu.org/licenses/>.

//! Barre de titre intégrée : sous-classement de la fenêtre créée par winit.
//!
//! La fenêtre garde son style système (ombre, coins arrondis, Aero Snap, animations) : seule la
//! barre de titre est retirée de la zone non cliente, et les tests de position indiquent à Windows
//! où se trouvent la zone de déplacement et le bouton agrandir (menu Snap Layouts).

use std::cell::{Cell, RefCell};

use slint::ComponentHandle;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{DWMWA_USE_IMMERSIVE_DARK_MODE, DwmSetWindowAttribute};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow, ScreenToClient,
};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::HiDpi::{GetDpiForWindow, GetSystemMetricsForDpi};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    TME_LEAVE, TME_NONCLIENT, TRACKMOUSEEVENT, TrackMouseEvent,
};
use windows::Win32::UI::Shell::{
    ABE_BOTTOM, ABE_LEFT, ABE_RIGHT, ABE_TOP, ABM_GETAUTOHIDEBAREX, APPBARDATA, DefSubclassProc,
    RemoveWindowSubclass, SHAppBarMessage, SetWindowSubclass,
};
use windows::Win32::UI::WindowsAndMessaging::*;

use crate::MainWindow;

const SUBCLASS_ID: usize = 0x41_54_42;
/// Classe des fenêtres créées par winit.
const WINIT_CLASS: &str = "Window Class";
/// Taille minimale et initiale de la zone visible, en pixels logiques.
const MIN_SIZE: (f32, f32) = (624.0, 400.0);
const INITIAL_SIZE: (f32, f32) = (1280.0, 880.0);
const TITLE_BAR_HEIGHT: f32 = 60.0;
const CAPTION_HEIGHT: f32 = 32.0;
const CAPTION_WIDTH: f32 = 46.0;

/// Zones interactives de la barre de titre, en pixels logiques.
#[derive(Clone, Copy, Default)]
pub struct Geometry {
    pub hamburger: bool,
    pub search_x: f32,
    pub search_y: f32,
    pub search_width: f32,
}

thread_local! {
    static WINDOW: Cell<isize> = const { Cell::new(0) };
    static HOOK: Cell<isize> = const { Cell::new(0) };
    static GEOMETRY: Cell<Geometry> = const { Cell::new(Geometry {
        hamburger: false, search_x: 0.0, search_y: 0.0, search_width: 0.0,
    }) };
    static DARK: Cell<bool> = const { Cell::new(false) };
    static PLACED: Cell<bool> = const { Cell::new(false) };
    static MAX_HOVER: Cell<bool> = const { Cell::new(false) };
    static MAX_PRESSED: Cell<bool> = const { Cell::new(false) };
    static UI: RefCell<Option<slint::Weak<MainWindow>>> = const { RefCell::new(None) };
}

/// À appeler avant la création de la fenêtre : le sous-classement s'applique alors dès
/// `WM_NCCREATE`, sans que la barre de titre système n'apparaisse jamais.
pub fn install_creation_hook() {
    // SAFETY : crochet limité au thread courant, avec une procédure `'static` de la bonne signature.
    let hook = unsafe { SetWindowsHookExW(WH_CBT, Some(cbt_proc), None, GetCurrentThreadId()) };
    if let Ok(hook) = hook {
        HOOK.set(hook.0 as isize);
    }
}

/// Mémorise l'interface à prévenir des changements d'état de la fenêtre.
pub fn set_ui(ui: &MainWindow) {
    UI.set(Some(ui.as_weak()));
}

/// Sous-classe la fenêtre si le crochet de création ne l'a pas fait (sans effet sinon).
pub fn attach(hwnd: isize) {
    remove_hook();
    if WINDOW.get() == hwnd {
        return;
    }
    let hwnd = HWND(hwnd as *mut _);
    subclass(hwnd);
    place(hwnd);
    refresh_frame(hwnd);
}

pub fn set_geometry(geometry: Geometry) {
    GEOMETRY.set(geometry);
}

/// Accorde la bordure et le menu système au thème de l'application.
pub fn set_dark(dark: bool) {
    DARK.set(dark);
    if let Some(hwnd) = window() {
        apply_dark(hwnd);
    }
}

pub fn minimize() {
    system_command(SC_MINIMIZE);
}

pub fn toggle_maximize() {
    if let Some(hwnd) = window() {
        // SAFETY : `hwnd` est la fenêtre vivante de ce thread.
        let zoomed = unsafe { IsZoomed(hwnd) }.as_bool();
        system_command(if zoomed { SC_RESTORE } else { SC_MAXIMIZE });
    }
}

pub fn close() {
    system_command(SC_CLOSE);
}

fn window() -> Option<HWND> {
    let hwnd = WINDOW.get();
    (hwnd != 0).then_some(HWND(hwnd as *mut _))
}

fn system_command(command: u32) {
    if let Some(hwnd) = window() {
        // SAFETY : message système standard, sans pointeur.
        let _ = unsafe {
            PostMessageW(
                Some(hwnd),
                WM_SYSCOMMAND,
                WPARAM(command as usize),
                LPARAM(0),
            )
        };
    }
}

fn remove_hook() {
    let hook = HOOK.replace(0);
    if hook != 0 {
        // SAFETY : identifiant renvoyé par `SetWindowsHookExW`, retiré une seule fois.
        let _ = unsafe { UnhookWindowsHookEx(HHOOK(hook as *mut _)) };
    }
}

unsafe extern "system" fn cbt_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HCBT_CREATEWND as i32 && WINDOW.get() == 0 {
        let hwnd = HWND(wparam.0 as *mut _);
        let mut name = [0u16; 32];
        // SAFETY : `hwnd` est la fenêtre en cours de création, le tampon est local.
        let length = unsafe { GetClassNameW(hwnd, &mut name) };
        if String::from_utf16_lossy(&name[..length.max(0) as usize]) == WINIT_CLASS {
            subclass(hwnd);
        }
    }
    // SAFETY : transmission inchangée au crochet suivant.
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

fn subclass(hwnd: HWND) {
    // SAFETY : fenêtre du thread courant et procédure `'static` sans donnée associée.
    if unsafe { SetWindowSubclass(hwnd, Some(subclass_proc), SUBCLASS_ID, 0) }.as_bool() {
        WINDOW.set(hwnd.0 as isize);
    }
}

fn refresh_frame(hwnd: HWND) {
    // SAFETY : recalcul du cadre sans déplacer ni redimensionner la fenêtre.
    let _ = unsafe {
        SetWindowPos(
            hwnd,
            None,
            0,
            0,
            0,
            0,
            SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
        )
    };
    apply_dark(hwnd);
}

fn apply_dark(hwnd: HWND) {
    let value = windows::core::BOOL::from(DARK.get());
    // SAFETY : attribut booléen lu pendant l'appel seulement. Échec sans conséquence (Windows 10 ancien).
    let _ = unsafe {
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            (&raw const value).cast(),
            size_of_val(&value) as u32,
        )
    };
}

fn scale(hwnd: HWND) -> f32 {
    // SAFETY : simple lecture sur une fenêtre vivante.
    match unsafe { GetDpiForWindow(hwnd) } {
        0 => 1.0,
        dpi => dpi as f32 / 96.0,
    }
}

/// Épaisseur des bordures de redimensionnement (horizontale, verticale), en pixels physiques.
fn frame(hwnd: HWND) -> (i32, i32) {
    // SAFETY : lectures de métriques système.
    unsafe {
        let dpi = GetDpiForWindow(hwnd);
        let padding = GetSystemMetricsForDpi(SM_CXPADDEDBORDER, dpi);
        (
            GetSystemMetricsForDpi(SM_CXSIZEFRAME, dpi) + padding,
            GetSystemMetricsForDpi(SM_CYSIZEFRAME, dpi) + padding,
        )
    }
}

fn monitor_info(hwnd: HWND) -> Option<MONITORINFO> {
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    // SAFETY : structure locale dont la taille est renseignée.
    unsafe { GetMonitorInfoW(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST), &mut info) }
        .as_bool()
        .then_some(info)
}

/// Taille initiale bornée à la zone de travail, fenêtre centrée.
fn place(hwnd: HWND) {
    if PLACED.replace(true) {
        return;
    }
    let Some(info) = monitor_info(hwnd) else {
        return;
    };
    let work = info.rcWork;
    let (frame_x, frame_y) = frame(hwnd);
    let s = scale(hwnd);
    let width = ((INITIAL_SIZE.0 * s) as i32 + 2 * frame_x).min(work.right - work.left);
    let height = ((INITIAL_SIZE.1 * s) as i32 + frame_y).min(work.bottom - work.top);
    // SAFETY : déplacement d'une fenêtre vivante du thread courant.
    let _ = unsafe {
        SetWindowPos(
            hwnd,
            None,
            work.left + (work.right - work.left - width) / 2,
            work.top + (work.bottom - work.top - height) / 2,
            width,
            height,
            SWP_FRAMECHANGED | SWP_NOZORDER | SWP_NOACTIVATE,
        )
    };
}

/// Laisse deux pixels à une barre des tâches masquée automatiquement, sinon une fenêtre agrandie
/// l'empêcherait de réapparaître.
fn reserve_auto_hide_bar(hwnd: HWND, client: &mut RECT) {
    let Some(info) = monitor_info(hwnd) else {
        return;
    };
    for edge in [ABE_LEFT, ABE_TOP, ABE_RIGHT, ABE_BOTTOM] {
        let mut data = APPBARDATA {
            cbSize: size_of::<APPBARDATA>() as u32,
            uEdge: edge,
            rc: info.rcMonitor,
            ..Default::default()
        };
        // SAFETY : structure locale correctement dimensionnée.
        if unsafe { SHAppBarMessage(ABM_GETAUTOHIDEBAREX, &mut data) } == 0 {
            continue;
        }
        match edge {
            ABE_LEFT => client.left += 2,
            ABE_TOP => client.top += 2,
            ABE_RIGHT => client.right -= 2,
            _ => client.bottom -= 2,
        }
    }
}

fn notify(update: impl FnOnce(MainWindow) + Send + 'static) {
    // Différé : ces messages peuvent arriver pendant un appel de Slint ou de winit.
    UI.with_borrow(|ui| {
        if let Some(ui) = ui {
            let _ = ui.upgrade_in_event_loop(update);
        }
    });
}

fn set_max_hover(hover: bool) {
    if MAX_HOVER.replace(hover) != hover {
        notify(move |ui| ui.set_max_hover(hover));
    }
}

fn set_max_pressed(pressed: bool) {
    if MAX_PRESSED.replace(pressed) != pressed {
        notify(move |ui| ui.set_max_pressed(pressed));
    }
}

/// Menu système au clic droit sur la barre : la procédure par défaut ne l'affiche pas une fois la
/// zone de titre ramenée dans la zone cliente. `lparam` porte la position à l'écran.
fn show_system_menu(hwnd: HWND, lparam: LPARAM) {
    // SAFETY : menu système de notre fenêtre, manipulé sur le thread qui la possède.
    unsafe {
        let menu = GetSystemMenu(hwnd, false);
        if menu.is_invalid() {
            return;
        }
        let zoomed = IsZoomed(hwnd).as_bool();
        let state = |enabled: bool| MF_BYCOMMAND | if enabled { MF_ENABLED } else { MF_GRAYED };
        let _ = EnableMenuItem(menu, SC_RESTORE, state(zoomed));
        let _ = EnableMenuItem(menu, SC_MOVE, state(!zoomed));
        let _ = EnableMenuItem(menu, SC_SIZE, state(!zoomed));
        let _ = EnableMenuItem(menu, SC_MINIMIZE, state(true));
        let _ = EnableMenuItem(menu, SC_MAXIMIZE, state(!zoomed));
        let _ = EnableMenuItem(menu, SC_CLOSE, state(true));
        let _ = SetMenuDefaultItem(menu, SC_CLOSE, 0);
        let command = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_RIGHTBUTTON,
            i32::from(lparam.0 as i16),
            i32::from((lparam.0 >> 16) as i16),
            None,
            hwnd,
            None,
        );
        if command.0 != 0 {
            system_command(command.0 as u32);
        }
    }
}

/// Test de position, en complément des bordures gérées par Windows.
fn hit_test(hwnd: HWND, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    // SAFETY : `WM_NCHITTEST` transmis tel quel à la procédure par défaut.
    let default = unsafe { DefWindowProcW(hwnd, WM_NCHITTEST, wparam, lparam) };
    let mut point = POINT {
        x: i32::from(lparam.0 as i16),
        y: i32::from((lparam.0 >> 16) as i16),
    };
    let mut client = RECT::default();
    // SAFETY : structures locales et fenêtre vivante.
    unsafe {
        if !ScreenToClient(hwnd, &mut point).as_bool() || GetClientRect(hwnd, &mut client).is_err()
        {
            return default;
        }
    }
    // Hors de la zone cliente : bordures gauche, droite et basse du système.
    if point.x < 0 || point.y < 0 || point.x >= client.right || point.y >= client.bottom {
        return default;
    }

    let s = scale(hwnd);
    let (frame_x, frame_y) = frame(hwnd);
    // SAFETY : simple lecture d'état.
    if !unsafe { IsZoomed(hwnd) }.as_bool() && point.y < frame_y {
        let code = if point.x < frame_x {
            HTTOPLEFT
        } else if point.x >= client.right - frame_x {
            HTTOPRIGHT
        } else {
            HTTOP
        };
        return LRESULT(code as isize);
    }

    let x = point.x as f32 / s;
    let y = point.y as f32 / s;
    let width = client.right as f32 / s;
    if y >= TITLE_BAR_HEIGHT {
        return LRESULT(HTCLIENT as isize);
    }
    if y < CAPTION_HEIGHT && x >= width - 3.0 * CAPTION_WIDTH {
        let maximize = x >= width - 2.0 * CAPTION_WIDTH && x < width - CAPTION_WIDTH;
        return LRESULT(if maximize { HTMAXBUTTON } else { HTCLIENT } as isize);
    }
    let geometry = GEOMETRY.get();
    let on_hamburger = geometry.hamburger && (4.0..44.0).contains(&x) && (10.0..50.0).contains(&y);
    let on_search = x >= geometry.search_x
        && x < geometry.search_x + geometry.search_width
        && y >= geometry.search_y
        && y < geometry.search_y + 32.0;
    LRESULT(if on_hamburger || on_search {
        HTCLIENT
    } else {
        HTCAPTION
    } as isize)
}

unsafe extern "system" fn subclass_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _id: usize,
    _data: usize,
) -> LRESULT {
    // SAFETY : transmission inchangée des paramètres reçus à la chaîne de sous-classement.
    let next = || unsafe { DefSubclassProc(hwnd, message, wparam, lparam) };
    let on_max = wparam.0 == HTMAXBUTTON as usize;

    match message {
        WM_NCCALCSIZE => {
            // SAFETY : `lparam` pointe sur un `RECT` (ou un `NCCALCSIZE_PARAMS` qui commence par
            // le même `RECT`), valide pendant le message.
            let rect = unsafe { &mut *(lparam.0 as *mut RECT) };
            let top = rect.top;
            // La procédure par défaut retire les bordures latérales et basse ; on rend le haut.
            // SAFETY : mêmes paramètres que le message reçu.
            let result = unsafe { DefWindowProcW(hwnd, message, wparam, lparam) };
            rect.top = top;
            // SAFETY : simple lecture d'état.
            if unsafe { IsZoomed(hwnd) }.as_bool() {
                rect.top += frame(hwnd).1;
                reserve_auto_hide_bar(hwnd, rect);
            }
            result
        }
        WM_NCHITTEST => hit_test(hwnd, wparam, lparam),
        WM_NCMOUSEMOVE => {
            set_max_hover(on_max);
            if on_max {
                let mut track = TRACKMOUSEEVENT {
                    cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE | TME_NONCLIENT,
                    hwndTrack: hwnd,
                    dwHoverTime: 0,
                };
                // SAFETY : structure locale correctement dimensionnée.
                let _ = unsafe { TrackMouseEvent(&mut track) };
            } else {
                set_max_pressed(false);
            }
            next()
        }
        WM_NCMOUSELEAVE | WM_MOUSEMOVE => {
            set_max_hover(false);
            set_max_pressed(false);
            next()
        }
        // La procédure par défaut dessinerait un bouton classique : le message est absorbé.
        WM_NCLBUTTONDOWN | WM_NCLBUTTONDBLCLK if on_max => {
            set_max_pressed(true);
            LRESULT(0)
        }
        WM_NCLBUTTONDOWN => {
            // La zone de déplacement ne parvient pas à Slint : le panneau superposé est fermé ici.
            notify(|ui| ui.invoke_dismiss_overlay());
            next()
        }
        WM_NCRBUTTONUP if wparam.0 == HTCAPTION as usize => {
            show_system_menu(hwnd, lparam);
            LRESULT(0)
        }
        WM_NCLBUTTONUP if on_max => {
            if MAX_PRESSED.get() {
                set_max_pressed(false);
                toggle_maximize();
            }
            LRESULT(0)
        }
        WM_GETMINMAXINFO => {
            let result = next();
            let s = scale(hwnd);
            let (frame_x, frame_y) = frame(hwnd);
            // SAFETY : `lparam` pointe sur un `MINMAXINFO` valide pendant le message.
            let info = unsafe { &mut *(lparam.0 as *mut MINMAXINFO) };
            info.ptMinTrackSize = POINT {
                x: (MIN_SIZE.0 * s) as i32 + 2 * frame_x,
                y: (MIN_SIZE.1 * s) as i32 + frame_y,
            };
            result
        }
        WM_DPICHANGED => {
            // winit met à jour l'échelle ; le rectangle proposé par Windows fait ensuite foi.
            let result = next();
            // SAFETY : `lparam` pointe sur le `RECT` suggéré, valide pendant le message.
            unsafe {
                let rect = *(lparam.0 as *const RECT);
                let _ = SetWindowPos(
                    hwnd,
                    None,
                    rect.left,
                    rect.top,
                    rect.right - rect.left,
                    rect.bottom - rect.top,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
            }
            result
        }
        WM_SHOWWINDOW => {
            if wparam.0 != 0 {
                place(hwnd);
                apply_dark(hwnd);
            }
            next()
        }
        WM_SETTINGCHANGE => {
            // winit suit alors le thème de Windows : on rétablit celui de l'application.
            let result = next();
            apply_dark(hwnd);
            result
        }
        WM_SIZE => {
            if wparam.0 != SIZE_MINIMIZED as usize {
                let maximized = wparam.0 == SIZE_MAXIMIZED as usize;
                notify(move |ui| ui.set_is_maximized(maximized));
            }
            next()
        }
        WM_NCDESTROY => {
            // SAFETY : retrait du sous-classement posé par `subclass`.
            let _ = unsafe { RemoveWindowSubclass(hwnd, Some(subclass_proc), SUBCLASS_ID) };
            WINDOW.set(0);
            next()
        }
        _ => next(),
    }
}
