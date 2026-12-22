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
//! Ouverture sans élévation : la demande est confiée à l'Explorateur déjà lancé, qui l'exécute
//! avec son propre jeton. Méthode documentée par Raymond Chen (« How can I launch an unelevated
//! process from my elevated process »).

use crate::icons::with_sta;
use std::sync::mpsc;
use std::time::Duration;
use windows::Win32::Foundation::E_FAIL;
use windows::Win32::System::Com::{
    CLSCTX_LOCAL_SERVER, CoAllowSetForegroundWindow, CoCreateInstance, IDispatch, IServiceProvider,
};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Shell::{
    IShellBrowser, IShellDispatch2, IShellFolderViewDual, IShellWindows, SID_STopLevelBrowser,
    SVGIO_BACKGROUND, SWC_DESKTOP, SWFO_NEEDDISPATCH, ShellWindows,
};
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::{BSTR, Interface};

/// Au-delà, l'Explorateur est considéré comme bloqué.
const TIMEOUT: Duration = Duration::from_secs(10);

/// `target` : protocole ou adresse. Aucun repli en cas d'échec : un lancement direct hériterait
/// de l'élévation.
pub(crate) fn open(target: &str) -> windows::core::Result<()> {
    let target = target.to_owned();
    let (sender, receiver) = mpsc::sync_channel(1);
    // Thread dédié : les appels COM sortants ne réentrent pas dans la boucle de l'interface et
    // l'attente reste bornée.
    std::thread::Builder::new()
        .name("explorateur".into())
        .spawn(move || {
            let _ = sender.send(with_sta(|| ask_explorer(&target)));
        })
        .map_err(|_| windows::core::Error::from(E_FAIL))?;
    receiver
        .recv_timeout(TIMEOUT)
        .unwrap_or_else(|_| Err(E_FAIL.into()))
}

fn ask_explorer(target: &str) -> windows::core::Result<()> {
    let empty = VARIANT::default();
    // 0 : CSIDL_DESKTOP.
    let desktop = VARIANT::from(0i32);
    let mut window = 0;

    // SAFETY: COM est initialisé sur ce thread (`with_sta`) ; les arguments sont des VARIANT et
    // des pointeurs de sortie valides pendant les appels.
    unsafe {
        let windows: IShellWindows = CoCreateInstance(&ShellWindows, None, CLSCTX_LOCAL_SERVER)?;
        let view: IDispatch = windows.FindWindowSW(
            &desktop,
            &empty,
            SWC_DESKTOP,
            &mut window,
            SWFO_NEEDDISPATCH,
        )?;
        let browser: IShellBrowser = view
            .cast::<IServiceProvider>()?
            .QueryService(&SID_STopLevelBrowser)?;
        let background: IDispatch = browser
            .QueryActiveShellView()?
            .GetItemObject(SVGIO_BACKGROUND)?;
        let shell: IShellDispatch2 = background
            .cast::<IShellFolderViewDual>()?
            .Application()?
            .cast()?;
        // Facultatif : autorise la fenêtre ouverte à passer au premier plan.
        let _ = CoAllowSetForegroundWindow(&shell, None);
        shell.ShellExecute(
            &BSTR::from(target),
            &empty,
            &empty,
            &empty,
            &VARIANT::from(SW_SHOWNORMAL.0),
        )
    }
}
