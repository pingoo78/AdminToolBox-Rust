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

//! Logique métier d'AdminToolBox : catalogue, disponibilité, lancement, icônes, informations
//! système, préférences et mises à jour. Aucune dépendance à l'interface graphique.

pub mod app_info;
pub mod availability;
pub mod catalog;
mod environment;
pub mod filter;
pub mod icons;
pub mod launcher;
pub mod models;
pub mod paths;
pub mod settings;
pub mod system_info;
pub mod theme;
mod unelevated;
pub mod update_check;
