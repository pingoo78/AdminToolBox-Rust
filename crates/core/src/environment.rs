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
//! Bloc d'environnement des processus lancés. Les variables de `HKCU\Environment`, modifiables
//! sans droits, se retrouvent dans le processus élevé : celles qui désignent le système ou qui
//! injectent du code dans les programmes .NET ne sont pas transmises.

use crate::paths;
use std::collections::BTreeMap;
use std::ffi::{OsStr, OsString};
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::path::Component;
use windows::Win32::System::Environment::{CreateEnvironmentBlock, DestroyEnvironmentBlock};

/// Variables qui reprennent leur valeur machine.
const MACHINE_NAMES: [&str; 12] = [
    "windir",
    "SystemRoot",
    "SystemDrive",
    "ComSpec",
    "PATHEXT",
    "ProgramFiles",
    "ProgramFiles(x86)",
    "ProgramW6432",
    "ProgramData",
    "CommonProgramFiles",
    "CommonProgramFiles(x86)",
    "CommonProgramW6432",
];

type Variables = Vec<(OsString, OsString)>;

/// Bloc UTF-16 à passer à `CreateProcessW` avec `CREATE_UNICODE_ENVIRONMENT`.
pub(crate) fn child_block() -> windows::core::Result<Vec<u16>> {
    Ok(merge(std::env::vars_os(), &machine_variables()?))
}

/// Fonction pure : `current` sans les variables d'injection, les valeurs de `machine` étant
/// prioritaires pour `MACHINE_NAMES`. Noms comparés sans tenir compte de la casse, bloc trié.
fn merge(
    current: impl IntoIterator<Item = (OsString, OsString)>,
    machine: &[(OsString, OsString)],
) -> Vec<u16> {
    let mut variables: BTreeMap<String, (OsString, OsString)> = current
        .into_iter()
        .filter(|(name, _)| !injects_code(&key(name)))
        .map(|(name, value)| (key(&name), (name, value)))
        .collect();

    for (name, value) in machine {
        let key = key(name);
        if MACHINE_NAMES
            .iter()
            .any(|trusted| trusted.to_uppercase() == key)
        {
            variables.insert(key, (name.clone(), value.clone()));
        }
    }

    let mut block = Vec::new();
    for (name, value) in variables.values() {
        block.extend(name.encode_wide());
        block.push(u16::from(b'='));
        block.extend(value.encode_wide());
        block.push(0);
    }
    if block.is_empty() {
        block.push(0);
    }
    block.push(0);
    block
}

fn key(name: &OsStr) -> String {
    name.to_string_lossy().to_uppercase()
}

/// Profileurs et crochets de démarrage .NET, couches de compatibilité.
fn injects_code(key: &str) -> bool {
    ["COR_", "CORECLR_", "COMPLUS_"]
        .iter()
        .any(|prefix| key.starts_with(prefix))
        || key == "DOTNET_STARTUP_HOOKS"
        || key == "__COMPAT_LAYER"
}

/// Variables système (jeton nul). Windows développe certaines d'entre elles avec
/// l'environnement du processus courant : celles-là sont recalculées par les API.
fn machine_variables() -> windows::core::Result<Variables> {
    let mut block = std::ptr::null_mut();
    // SAFETY: pointeur de sortie valide ; aucun jeton, aucun héritage.
    unsafe { CreateEnvironmentBlock(&mut block, None, false)? };
    // SAFETY: en cas de succès, le bloc est doublement terminé par zéro.
    let mut variables = unsafe { parse(block.cast_const().cast()) };
    // SAFETY: bloc alloué ci-dessus, détruit une fois et plus utilisé ensuite.
    let _ = unsafe { DestroyEnvironmentBlock(block) };

    let windows = paths::windows_directory();
    let mut drive = OsString::new();
    if let Some(Component::Prefix(prefix)) = windows.components().next() {
        drive.push(prefix.as_os_str());
    }
    let mut program_data = drive.clone();
    program_data.push(r"\ProgramData");

    let computed = [
        ("windir", windows.clone().into_os_string()),
        ("SystemRoot", windows.into_os_string()),
        ("SystemDrive", drive),
        (
            "ComSpec",
            paths::system_directory().join("cmd.exe").into_os_string(),
        ),
        ("ProgramData", program_data),
        ("ProgramFiles", paths::program_files().into_os_string()),
        ("ProgramW6432", paths::program_files().into_os_string()),
        (
            "ProgramFiles(x86)",
            paths::program_files_x86().into_os_string(),
        ),
    ];
    // Ajoutées à la fin : `merge` retient la dernière valeur d'un même nom.
    variables.extend(
        computed
            .into_iter()
            .map(|(name, value)| (OsString::from(name), value)),
    );
    Ok(variables)
}

/// # Safety
/// `block` doit être une suite de chaînes UTF-16 terminées par zéro, suivie d'une chaîne vide.
unsafe fn parse(mut block: *const u16) -> Variables {
    let mut variables = Vec::new();
    loop {
        let mut length = 0;
        // SAFETY: la lecture s'arrête au zéro terminal de la chaîne courante.
        while unsafe { *block.add(length) } != 0 {
            length += 1;
        }
        if length == 0 {
            return variables;
        }
        // SAFETY: `length` unités viennent d'être lues.
        let entry = unsafe { std::slice::from_raw_parts(block, length) };
        // Un nom peut commencer par « = » (répertoire courant d'un lecteur).
        if let Some(equals) = entry.iter().skip(1).position(|&c| c == u16::from(b'=')) {
            variables.push((
                OsString::from_wide(&entry[..=equals]),
                OsString::from_wide(&entry[equals + 2..]),
            ));
        }
        // SAFETY: la chaîne suivante commence après le zéro terminal.
        block = unsafe { block.add(length + 1) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn variables(pairs: &[(&str, &str)]) -> Variables {
        pairs
            .iter()
            .map(|(name, value)| (name.into(), value.into()))
            .collect()
    }

    fn entries(block: &[u16]) -> Vec<String> {
        assert!(block.ends_with(&[0, 0]));
        block[..block.len() - 2]
            .split(|&c| c == 0)
            .map(String::from_utf16_lossy)
            .collect()
    }

    #[test]
    fn valeurs_machine_prioritaires_sans_tenir_compte_de_la_casse() {
        let current = variables(&[
            ("WINDIR", r"C:\faux"),
            ("comspec", r"C:\faux\cmd.exe"),
            ("Path", r"C:\outils"),
            ("TEMP", r"C:\Temp"),
        ]);
        let machine = variables(&[
            ("windir", r"C:\Windows"),
            ("ComSpec", r"C:\Windows\System32\cmd.exe"),
            ("Path", r"C:\machine"),
            ("PATHEXT", ".EXE"),
            ("TEMP", r"C:\Windows\TEMP"),
        ]);
        assert_eq!(
            entries(&merge(current, &machine)),
            [
                r"ComSpec=C:\Windows\System32\cmd.exe",
                r"Path=C:\outils",
                "PATHEXT=.EXE",
                r"TEMP=C:\Temp",
                r"windir=C:\Windows",
            ]
        );
    }

    #[test]
    fn injections_retirees() {
        let current = variables(&[
            ("COR_ENABLE_PROFILING", "1"),
            ("cor_profiler_path", "x.dll"),
            ("CoreClr_Profiler", "{}"),
            ("COMPlus_Version", "v4"),
            ("Dotnet_Startup_Hooks", "x.dll"),
            ("__compat_layer", "RunAsInvoker"),
            ("DOTNET_ROOT", "conservée"),
            ("CORP", "conservée"),
        ]);
        assert_eq!(
            entries(&merge(current, &[])),
            ["CORP=conservée", "DOTNET_ROOT=conservée"]
        );
    }

    #[test]
    fn bloc_vide_doublement_termine() {
        assert_eq!(merge(Variables::new(), &[]), [0, 0]);
    }

    #[test]
    fn variables_machine_de_confiance() {
        let block = merge(Variables::new(), &machine_variables().expect("bloc"));
        let entries = entries(&block);
        for name in MACHINE_NAMES {
            assert!(
                entries.iter().any(|entry| entry
                    .split_once('=')
                    .is_some_and(|(n, v)| n.eq_ignore_ascii_case(name) && !v.is_empty())),
                "{name} absente"
            );
        }
        assert_eq!(entries.len(), MACHINE_NAMES.len());
    }
}
