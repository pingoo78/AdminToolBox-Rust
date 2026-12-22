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

//! Présence des outils sur le poste et résolution de chemins dans des dossiers de confiance.

use crate::models::ToolItem;
use crate::paths;
use std::path::{Component, Path, PathBuf};
use windows::ApplicationModel::{Package, PackageSignatureKind};
use windows::Management::Deployment::PackageManager;
use windows::Win32::Storage::FileSystem::{
    FILE_ATTRIBUTE_DIRECTORY, GetFileAttributesW, INVALID_FILE_ATTRIBUTES,
};
use windows::Win32::System::Registry::{
    HKEY, HKEY_CLASSES_ROOT, KEY_READ, RegCloseKey, RegOpenKeyExW,
};
use windows::core::{HSTRING, PCWSTR};

/// Utile pour les consoles RSAT/Active Directory absentes des postes non-serveur.
/// Un protocole est toujours considéré comme disponible.
pub fn is_available(tool: &ToolItem) -> bool {
    resolve_tool_file(tool, tool.icon_lookup_file()).is_some() || is_protocol(&tool.file_name)
}

/// Chemin vers lequel pointe l'icône de l'outil, ou `None` (outil absent ou icône introuvable).
pub fn resolve_icon_source(tool: &ToolItem) -> Option<PathBuf> {
    resolve_tool_file(tool, tool.icon_lookup_file()).map(PathBuf::from)
}

/// Chemin absolu de confiance, ou protocole tel quel.
pub fn resolve_launch_target(tool: &ToolItem) -> Option<String> {
    if is_protocol(&tool.file_name) {
        Some(tool.file_name.to_string())
    } else {
        resolve_tool_file(tool, &tool.file_name)
    }
}

/// Un outil fourni par un paquet MSIX (Windows Terminal) n'est cherché que dans le dossier
/// d'installation du paquet : son alias d'exécution se trouve dans le profil, donc modifiable.
fn resolve_tool_file(tool: &ToolItem, file_name: &str) -> Option<String> {
    match tool.icon_package_family_name {
        Some(family_name) => resolve_packaged_full_path(family_name, file_name)
            .map(|path| path.to_string_lossy().into_owned()),
        None => resolve_full_path(file_name),
    }
}

fn is_protocol(file_name: &str) -> bool {
    file_name.ends_with(':')
}

/// Résout le chemin complet d'un exécutable ou d'une console système.
/// L'application étant élevée, seuls des dossiers protégés en écriture sont consultés : le PATH
/// (qui peut contenir des dossiers modifiables par un utilisateur standard) est volontairement
/// ignoré.
fn resolve_full_path(file_name: &str) -> Option<String> {
    if is_protocol(file_name) {
        return protocol_registered(file_name.trim_end_matches(':')).then(|| file_name.to_string());
    }

    // Chemin absolu fourni par le catalogue (donnée de confiance). Un chemin partiellement
    // enraciné (« \x », « C:x ») dépendrait du lecteur ou du répertoire courant : refusé.
    let path = Path::new(file_name);
    if matches!(
        path.components().next(),
        Some(Component::Prefix(_) | Component::RootDir)
    ) {
        return (path.is_absolute() && file_exists(path)).then(|| file_name.to_string());
    }

    let system_directory = paths::system_directory();
    let windows_directory = paths::windows_directory();
    let candidate_directories = [
        system_directory.clone(),
        windows_directory.clone(),
        windows_directory.join("SysWOW64"),
        system_directory.join("WindowsPowerShell").join("v1.0"),
    ];

    candidate_directories
        .into_iter()
        .map(|directory| directory.join(file_name))
        .find(|candidate| file_exists(candidate))
        .map(|candidate| candidate.to_string_lossy().into_owned())
}

/// Équivalent de `File.Exists` : on lit seulement les attributs, sans ouvrir le fichier.
pub(crate) fn file_exists(path: &Path) -> bool {
    let wide = HSTRING::from(path.as_os_str());
    // SAFETY: `wide` est terminée par zéro et vit pendant l'appel.
    let attributes = unsafe { GetFileAttributesW(PCWSTR(wide.as_ptr())) };
    attributes != INVALID_FILE_ATTRIBUTES && attributes & FILE_ATTRIBUTE_DIRECTORY.0 == 0
}

fn protocol_registered(scheme: &str) -> bool {
    let scheme = HSTRING::from(scheme);
    let mut key = HKEY::default();
    // SAFETY: chaîne terminée par zéro et pointeur de sortie valide.
    let status = unsafe {
        RegOpenKeyExW(
            HKEY_CLASSES_ROOT,
            PCWSTR(scheme.as_ptr()),
            None,
            KEY_READ,
            &mut key,
        )
    };
    if status.is_err() {
        return false;
    }
    // SAFETY: clé ouverte ci-dessus, fermée une seule fois.
    let _ = unsafe { RegCloseKey(key) };
    true
}

/// Chemin d'un fichier dans le dossier d'installation réel d'un paquet MSIX de confiance.
/// Toute erreur donne `None`.
fn resolve_packaged_full_path(family_name: &str, file_name: &str) -> Option<PathBuf> {
    let package = find_package(family_name).ok().flatten()?;
    let location = package.InstalledPath().ok()?;
    let candidate = PathBuf::from(location.to_os_string()).join(file_name);
    file_exists(&candidate).then_some(candidate)
}

fn find_package(family_name: &str) -> windows::core::Result<Option<Package>> {
    // Identifiant de sécurité vide : utilisateur courant.
    let packages = PackageManager::new()?.FindPackagesByUserSecurityIdPackageFamilyName(
        &HSTRING::new(),
        &HSTRING::from(family_name),
    )?;
    Ok(packages.into_iter().find(|package| {
        matches!(
            (package.IsDevelopmentMode(), package.SignatureKind()),
            (Ok(development), Ok(signature)) if is_trusted_package(development, signature)
        )
    }))
}

/// Un paquet en mode développeur ou signé hors Store/système/entreprise peut pointer vers des
/// fichiers choisis par un utilisateur standard.
fn is_trusted_package(development_mode: bool, signature: PackageSignatureKind) -> bool {
    !development_mode
        && [
            PackageSignatureKind::Store,
            PackageSignatureKind::System,
            PackageSignatureKind::Enterprise,
        ]
        .contains(&signature)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::ToolCategory;

    fn tool(file_name: &'static str) -> ToolItem {
        ToolItem::new("Test", "Test", ToolCategory::Systeme, file_name)
    }

    #[test]
    fn regedit_disponible_et_absolu() {
        let tool = tool("regedit.exe");
        assert!(is_available(&tool));
        let target = resolve_launch_target(&tool);
        assert!(target.is_some_and(|t| Path::new(&t).is_absolute()));
        assert!(resolve_icon_source(&tool).is_some_and(|p| p.is_absolute()));
    }

    #[test]
    fn fichier_inexistant() {
        let tool = tool("__admintoolbox_absent__.exe");
        assert!(!is_available(&tool));
        assert_eq!(resolve_launch_target(&tool), None);
        assert_eq!(resolve_icon_source(&tool), None);
    }

    #[test]
    fn repertoire_courant_et_dossiers_ignores() {
        // Présent dans le répertoire courant des tests, mais dans aucun dossier de confiance.
        assert_eq!(resolve_launch_target(&tool("Cargo.toml")), None);
        assert_eq!(resolve_launch_target(&tool(r"\Windows\regedit.exe")), None);
        assert!(!file_exists(&paths::windows_directory()));
    }

    #[test]
    fn protocoles() {
        let unknown = tool("__admintoolbox_absent__:");
        assert!(is_available(&unknown));
        assert_eq!(
            resolve_launch_target(&unknown).as_deref(),
            Some("__admintoolbox_absent__:")
        );
        assert_eq!(resolve_icon_source(&unknown), None);
    }

    #[test]
    fn paquets_de_confiance() {
        use PackageSignatureKind as Kind;
        for kind in [Kind::Store, Kind::System, Kind::Enterprise] {
            assert!(is_trusted_package(false, kind));
            assert!(!is_trusted_package(true, kind));
        }
        assert!(!is_trusted_package(false, Kind::None));
        assert!(!is_trusted_package(false, Kind::Developer));
    }

    #[test]
    fn paquet_inconnu() {
        assert_eq!(
            resolve_packaged_full_path("Absent_0000000000000", "wt.exe"),
            None
        );
        assert_eq!(resolve_packaged_full_path("nom invalide", "wt.exe"), None);
    }
}
