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

//! Dossiers système, obtenus par les API Windows et jamais par les variables d'environnement
//! (modifiables par un utilisateur standard, alors que l'application est élevée).

use std::ffi::OsString;
use std::os::windows::ffi::OsStringExt;
use std::path::PathBuf;
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::System::SystemInformation::{GetSystemDirectoryW, GetSystemWindowsDirectoryW};
use windows::Win32::UI::Shell::{
    FOLDERID_LocalAppData, FOLDERID_ProgramFiles, FOLDERID_ProgramFilesX86, KF_FLAG_DEFAULT,
    SHGetKnownFolderPath,
};
use windows::core::GUID;

// Les replis ne servent que si l'API échoue : un chemin vide serait résolu depuis le répertoire
// courant, ce qu'il faut absolument éviter.

pub fn system_directory() -> PathBuf {
    // SAFETY: le tampon est passé avec sa longueur.
    read_directory(|buffer| unsafe { GetSystemDirectoryW(Some(buffer)) })
        .unwrap_or_else(|| PathBuf::from(r"C:\Windows\System32"))
}

pub fn windows_directory() -> PathBuf {
    // SAFETY: le tampon est passé avec sa longueur.
    read_directory(|buffer| unsafe { GetSystemWindowsDirectoryW(Some(buffer)) })
        .unwrap_or_else(|| PathBuf::from(r"C:\Windows"))
}

pub fn program_files() -> PathBuf {
    known_folder(&FOLDERID_ProgramFiles).unwrap_or_else(|| PathBuf::from(r"C:\Program Files"))
}

pub fn program_files_x86() -> PathBuf {
    known_folder(&FOLDERID_ProgramFilesX86)
        .unwrap_or_else(|| PathBuf::from(r"C:\Program Files (x86)"))
}

pub fn local_app_data() -> Option<PathBuf> {
    known_folder(&FOLDERID_LocalAppData)
}

/// Appelle une API « remplis ce tampon » qui renvoie la longueur écrite, ou 0 en cas d'échec.
fn read_directory(read: impl Fn(&mut [u16]) -> u32) -> Option<PathBuf> {
    let mut buffer = vec![0u16; 260];
    loop {
        let length = read(&mut buffer) as usize;
        if length == 0 {
            return None;
        }
        if length < buffer.len() {
            return Some(OsString::from_wide(&buffer[..length]).into());
        }
        // Tampon trop petit : `length` est la taille nécessaire.
        buffer.resize(length + 1, 0);
    }
}

fn known_folder(id: &GUID) -> Option<PathBuf> {
    // SAFETY: `id` est un GUID valide ; aucun jeton, donc utilisateur courant.
    let raw = unsafe { SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None) }.ok()?;
    // SAFETY: en cas de succès, `raw` est une chaîne UTF-16 terminée par zéro.
    let path = PathBuf::from(OsString::from_wide(unsafe { raw.as_wide() }));
    // SAFETY: tampon alloué par le shell, libéré une seule fois et plus utilisé ensuite.
    unsafe { CoTaskMemFree(Some(raw.0.cast_const().cast())) };
    (!path.as_os_str().is_empty()).then_some(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dossiers_absolus() {
        for path in [
            system_directory(),
            windows_directory(),
            program_files(),
            program_files_x86(),
        ] {
            assert!(path.is_absolute() && path.is_dir(), "{}", path.display());
        }
        assert!(local_app_data().is_some_and(|p| p.is_absolute()));
    }
}
