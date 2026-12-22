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

//! Lancement des outils, avec le jeton (élevé) du processus courant.

use crate::availability::resolve_launch_target;
use crate::icons::with_sta;
use crate::models::ToolItem;
use crate::paths;
use std::fmt;
use windows::Win32::Foundation::ERROR_CANCELLED;
use windows::Win32::UI::Shell::{
    SEE_MASK_FLAG_NO_UI, SEE_MASK_NOASYNC, SHELLEXECUTEINFOW, ShellExecuteExW,
};
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::{HSTRING, PCWSTR};

/// `Display` produit le message français montré à l'utilisateur.
#[derive(Debug)]
pub struct LaunchError {
    pub tool_name: &'static str,
}

impl fmt::Display for LaunchError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "Impossible de lancer « {} ». L'outil n'est peut-être pas installé sur ce poste (RSAT manquant ?).",
            self.tool_name
        )
    }
}

impl std::error::Error for LaunchError {}

/// Un refus de l'invite UAC par l'utilisateur n'est pas une erreur (renvoie `Ok`).
pub fn launch(tool: &ToolItem) -> Result<(), LaunchError> {
    let error = || LaunchError {
        tool_name: tool.name,
    };
    let target = resolve_launch_target(tool).ok_or_else(error)?;

    let file = HSTRING::from(target);
    let parameters = HSTRING::from(tool.arguments);
    let directory = HSTRING::from(paths::system_directory().as_os_str());

    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        // NOASYNC : l'appel se termine avant le retour ; NO_UI : l'erreur est affichée par nous.
        fMask: SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI,
        lpFile: PCWSTR(file.as_ptr()),
        lpParameters: PCWSTR(parameters.as_ptr()),
        lpDirectory: PCWSTR(directory.as_ptr()),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };

    // Les extensions du shell exigent COM en STA.
    // SAFETY: `info` est initialisée et les chaînes qu'elle référence vivent pendant l'appel.
    match with_sta(|| unsafe { ShellExecuteExW(&mut info) }) {
        Ok(()) => Ok(()),
        Err(e) if e.code() == ERROR_CANCELLED.to_hresult() => Ok(()),
        Err(_) => Err(error()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::ToolCategory;

    #[test]
    fn message_d_erreur() {
        let error = LaunchError {
            tool_name: "Gestion DNS",
        };
        assert_eq!(
            error.to_string(),
            "Impossible de lancer « Gestion DNS ». L'outil n'est peut-être pas installé sur ce poste (RSAT manquant ?)."
        );
    }

    #[test]
    fn cible_introuvable() {
        // Seul cas où `launch` peut être appelé en test : rien n'est exécuté.
        let tool = ToolItem::new(
            "Absent",
            "Absent",
            ToolCategory::Systeme,
            "__admintoolbox_absent__.exe",
        );
        assert!(launch(&tool).is_err_and(|e| e.tool_name == "Absent"));
    }

    /// Ouvre brièvement une console : à lancer à la main avec `--ignored`.
    #[test]
    #[ignore = "lance réellement un processus"]
    fn lance_un_processus_inoffensif() {
        let mut tool = ToolItem::new("Test", "", ToolCategory::Consoles, "cmd.exe");
        tool.arguments = "/c exit";
        assert!(launch(&tool).is_ok());
    }
}
