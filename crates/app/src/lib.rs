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

slint::include_modules!();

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
