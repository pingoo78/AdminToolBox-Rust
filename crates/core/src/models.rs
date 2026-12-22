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

//! Modèles de données partagés.

use std::borrow::Cow;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ToolCategory {
    Systeme,
    Reseau,
    Securite,
    ActiveDirectory,
    Consoles,
}

/// Raccourci vers un outil Windows (exécutable, console MMC, applet du panneau de configuration
/// ou protocole) lançable depuis la toolbox.
#[derive(Debug, Clone)]
pub struct ToolItem {
    pub name: &'static str,
    pub description: &'static str,
    pub category: ToolCategory,
    /// Fichier ou protocole à ouvrir (« eventvwr.msc », « windowsdefender: »...).
    pub file_name: Cow<'static, str>,
    pub arguments: &'static str,
    /// Fichier dont on extrait l'icône, s'il diffère de `file_name`.
    pub icon_file_name: Option<Cow<'static, str>>,
    /// Famille du paquet MSIX qui contient le programme : celui-ci est lancé, et son icône extraite,
    /// depuis le dossier d'installation protégé du paquet.
    pub icon_package_family_name: Option<&'static str>,
    /// Image PNG prête à l'emploi (chemin absolu), prioritaire sur toute extraction.
    pub icon_image_path: Option<String>,
    /// Prérequis affiché quand l'outil est absent (par défaut : message RSAT).
    pub unavailable_hint: Option<&'static str>,
}

impl ToolItem {
    pub fn new(
        name: &'static str,
        description: &'static str,
        category: ToolCategory,
        file_name: impl Into<Cow<'static, str>>,
    ) -> Self {
        Self {
            name,
            description,
            category,
            file_name: file_name.into(),
            arguments: "",
            icon_file_name: None,
            icon_package_family_name: None,
            icon_image_path: None,
            unavailable_hint: None,
        }
    }

    pub fn icon_lookup_file(&self) -> &str {
        self.icon_file_name.as_deref().unwrap_or(&self.file_name)
    }

    /// Ligne de commande réellement lancée, affichée dans l'infobulle.
    pub fn command_line(&self) -> String {
        if self.arguments.is_empty() {
            self.file_name.to_string()
        } else {
            format!("{} {}", self.file_name, self.arguments)
        }
    }

    /// Texte de l'infobulle.
    pub fn tooltip(&self, available: bool) -> String {
        let suffix = if available {
            ""
        } else {
            "\n(indisponible sur ce poste)"
        };
        format!(
            "{}\nCommande : {}{suffix}",
            self.description,
            self.command_line()
        )
    }
}
