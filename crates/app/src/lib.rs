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

//! Interface d'AdminToolBox. Séparée de l'exécutable pour que ses tests n'héritent pas du manifeste
//! administrateur.

mod app;
mod titlebar;

use windows::Win32::System::LibraryLoader::{
    LOAD_LIBRARY_SEARCH_SYSTEM32, SetDefaultDllDirectories,
};

slint::include_modules!();

/// Limite à System32 les DLL chargées en cours d'exécution, en complément de l'option de l'éditeur de
/// liens (voir build.rs) qui couvre celles importées au démarrage.
pub fn restrict_dll_search() {
    // SAFETY : réglage du processus, sans pointeur. Un échec laisse le comportement par défaut.
    let _ = unsafe { SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32) };
}

/// Lance l'application et rend la main à sa fermeture.
pub fn run() -> Result<(), slint::PlatformError> {
    titlebar::install_creation_hook();
    let ui = MainWindow::new()?;
    app::setup(&ui);
    ui.show()?;
    app::after_show(&ui);
    slint::run_event_loop()?;
    ui.hide()
}
