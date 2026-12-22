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

//! Préférences JSON sous `%LocalAppData%\AdminToolBox-Rust\settings.json`.
//!
//! Même format que la version .NET. Au premier lancement, les préférences de celle-ci
//! (`%LocalAppData%\AdminToolBox\settings.json`) sont importées en lecture seule.

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use serde::Serialize;
use serde_json::Value;

use crate::paths;

const FILE_NAME: &str = "settings.json";
const DIRECTORY: &str = "AdminToolBox-Rust";
/// Dossier de la version .NET, lu au premier lancement et jamais modifié.
const LEGACY_DIRECTORY: &str = "AdminToolBox";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ThemePreference {
    #[default]
    Default,
    Light,
    Dark,
}

impl ThemePreference {
    fn as_str(self) -> &'static str {
        match self {
            Self::Default => "Default",
            Self::Light => "Light",
            Self::Dark => "Dark",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AppSettings {
    pub theme: ThemePreference,
    pub favorites: Vec<String>,
    pub info_panels_collapsed: bool,
}

/// Forme sérialisée, identique à celle de la version .NET.
#[derive(Serialize)]
#[serde(rename_all = "PascalCase")]
struct SettingsFile<'a> {
    theme: &'a str,
    favorites: &'a [String],
    info_panels_collapsed: bool,
}

impl AppSettings {
    /// Ne panique jamais : valeurs par défaut si le fichier est absent ou invalide.
    pub fn load() -> Self {
        match paths::local_app_data() {
            Some(root) => load_from(
                &root.join(DIRECTORY).join(FILE_NAME),
                &root.join(LEGACY_DIRECTORY).join(FILE_NAME),
            ),
            None => Self::default(),
        }
    }

    /// Écriture best-effort et atomique : un échec est ignoré.
    pub fn save(&self) {
        if let Some(root) = paths::local_app_data() {
            // Persistance best-effort : une écriture ratée ne doit pas planter l'application.
            let _ = save_to(self, &root.join(DIRECTORY).join(FILE_NAME));
        }
    }

    pub fn is_favorite(&self, name: &str) -> bool {
        self.favorites.iter().any(|f| f == name)
    }

    /// Inverse l'état favori et renvoie le nouvel état.
    pub fn toggle_favorite(&mut self, name: &str) -> bool {
        if self.is_favorite(name) {
            // Retire aussi les doublons d'un fichier modifié à la main.
            self.favorites.retain(|f| f != name);
            false
        } else {
            self.favorites.push(name.to_owned());
            true
        }
    }
}

/// Lit `primary` ; `legacy` n'est consulté que si `primary` n'existe pas.
fn load_from(primary: &Path, legacy: &Path) -> AppSettings {
    let content = match fs::read_to_string(primary) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => fs::read_to_string(legacy),
        other => other,
    };
    content.map(|text| parse(&text)).unwrap_or_default()
}

/// Lecture champ par champ : une valeur invalide ne fait pas perdre les autres.
fn parse(text: &str) -> AppSettings {
    let Ok(json) = serde_json::from_str::<Value>(text.trim_start_matches('\u{feff}')) else {
        return AppSettings::default();
    };

    AppSettings {
        theme: match json.get("Theme").and_then(Value::as_str) {
            Some("Light") => ThemePreference::Light,
            Some("Dark") => ThemePreference::Dark,
            _ => ThemePreference::Default,
        },
        favorites: json
            .get("Favorites")
            .and_then(Value::as_array)
            .map(|items| {
                items
                    .iter()
                    .filter_map(|v| v.as_str().map(str::to_owned))
                    .collect()
            })
            .unwrap_or_default(),
        info_panels_collapsed: json
            .get("InfoPanelsCollapsed")
            .and_then(Value::as_bool)
            .unwrap_or(false),
    }
}

/// Écrit dans un fichier temporaire du même dossier, puis le renomme sur la cible.
fn save_to(settings: &AppSettings, path: &Path) -> io::Result<()> {
    static COUNTER: AtomicU32 = AtomicU32::new(0);

    if let Some(directory) = path.parent() {
        fs::create_dir_all(directory)?;
    }

    let json = serde_json::to_vec(&SettingsFile {
        theme: settings.theme.as_str(),
        favorites: &settings.favorites,
        info_panels_collapsed: settings.info_panels_collapsed,
    })?;

    let temporary = temporary_path(path, COUNTER.fetch_add(1, Ordering::Relaxed));
    let result = write_new(&temporary, &json).and_then(|()| fs::rename(&temporary, path));
    if result.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    result
}

fn temporary_path(path: &Path, sequence: u32) -> PathBuf {
    path.with_extension(format!("{}-{sequence}.tmp", std::process::id()))
}

fn write_new(path: &Path, content: &[u8]) -> io::Result<()> {
    // `create_new` : ne suit jamais un fichier ou un lien déjà présent.
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)?;
    file.write_all(content)?;
    file.sync_all()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Dossier temporaire propre à un test, supprimé à la fin. Aucun test ne touche
    /// les vraies préférences.
    struct TempDir(PathBuf);

    impl TempDir {
        fn new(label: &str) -> Self {
            let path =
                std::env::temp_dir().join(format!("atb-settings-{label}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(&path).unwrap();
            Self(path)
        }

        fn file(&self, name: &str) -> PathBuf {
            self.0.join(name)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn invalid_fields_do_not_lose_the_others() {
        let settings =
            parse(r#"{"Theme":"Rose","Favorites":["A",null,"B"],"InfoPanelsCollapsed":true}"#);
        assert_eq!(settings.theme, ThemePreference::Default);
        assert_eq!(settings.favorites, ["A", "B"]);
        assert!(settings.info_panels_collapsed);

        let settings =
            parse("\u{feff}{\"Theme\":\"Dark\",\"Favorites\":null,\"InfoPanelsCollapsed\":null}");
        assert_eq!(settings.theme, ThemePreference::Dark);
        assert!(settings.favorites.is_empty());
        assert!(!settings.info_panels_collapsed);

        assert_eq!(parse("{}"), AppSettings::default());
        assert_eq!(parse("null"), AppSettings::default());
        assert_eq!(parse("{pas du json"), AppSettings::default());
    }

    #[test]
    fn legacy_is_imported_but_never_written() {
        let dir = TempDir::new("legacy");
        let primary = dir.file("nouveau").join(FILE_NAME);
        let legacy = dir.file("ancien.json");
        let original = r#"{"Theme":"Light","Favorites":["Éditeur"],"InfoPanelsCollapsed":false}"#;
        fs::write(&legacy, original).unwrap();

        let mut settings = load_from(&primary, &legacy);
        assert_eq!(settings.theme, ThemePreference::Light);
        assert_eq!(settings.favorites, ["Éditeur"]);

        settings.theme = ThemePreference::Dark;
        save_to(&settings, &primary).unwrap();
        assert_eq!(load_from(&primary, &legacy), settings);
        assert_eq!(fs::read_to_string(&legacy).unwrap(), original);
    }

    #[test]
    fn invalid_primary_does_not_fall_back_to_legacy() {
        let dir = TempDir::new("invalid");
        fs::write(dir.file("primary.json"), "oups").unwrap();
        fs::write(dir.file("legacy.json"), r#"{"Theme":"Light"}"#).unwrap();
        let settings = load_from(&dir.file("primary.json"), &dir.file("legacy.json"));
        assert_eq!(settings, AppSettings::default());
    }

    #[test]
    fn save_replaces_and_leaves_no_temporary_file() {
        let dir = TempDir::new("save");
        let path = dir.file(FILE_NAME);
        let mut settings = AppSettings::default();
        save_to(&settings, &path).unwrap();
        settings.toggle_favorite("A");
        save_to(&settings, &path).unwrap();

        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            r#"{"Theme":"Default","Favorites":["A"],"InfoPanelsCollapsed":false}"#
        );
        assert_eq!(fs::read_dir(&dir.0).unwrap().count(), 1);
    }

    #[test]
    fn toggle_favorite_returns_the_new_state() {
        let mut settings = AppSettings::default();
        assert!(settings.toggle_favorite("A"));
        assert!(settings.is_favorite("A"));
        assert!(!settings.toggle_favorite("A"));
        assert!(!settings.is_favorite("A"));

        settings.favorites = vec!["B".into(), "B".into()];
        assert!(!settings.toggle_favorite("B"));
        assert!(settings.favorites.is_empty());
    }
}
