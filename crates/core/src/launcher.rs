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
//! Lancement des outils avec le jeton (élevé) du processus courant, sans jamais passer par
//! `ShellExecute` : les associations de `HKCU\Software\Classes` sont modifiables sans droits et
//! permettraient de faire exécuter n'importe quel programme en administrateur.

use crate::availability::resolve_launch_target;
use crate::models::ToolItem;
use crate::{environment, paths, unelevated};
use std::fmt;
use std::path::{Path, PathBuf};
use windows::Win32::System::Threading::{
    CREATE_NEW_CONSOLE, CREATE_UNICODE_ENVIRONMENT, CreateProcessW, PROCESS_INFORMATION,
    STARTF_USESHOWWINDOW, STARTUPINFOW,
};
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::{HSTRING, Owned, PWSTR};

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

pub fn launch(tool: &ToolItem) -> Result<(), LaunchError> {
    let error = || LaunchError {
        tool_name: tool.name,
    };
    let plan = plan_for(tool).ok_or_else(error)?;
    match plan {
        LaunchPlan::Process {
            application,
            command_line,
        } => create_process(&application, &command_line)
            .map(drop)
            .map_err(|_| error()),
        LaunchPlan::Unelevated { target } => unelevated::open(&target).map_err(|_| error()),
    }
}

/// Ouvre une adresse `https` dans le navigateur, sans élévation. Attend la réponse de
/// l'Explorateur (délai borné) : à appeler hors du thread de l'interface.
pub fn open_url(url: &str) -> Result<(), LaunchError> {
    let error = || LaunchError { tool_name: "Lien" };
    if !is_https_url(url) {
        return Err(error());
    }
    unelevated::open(url).map_err(|_| error())
}

fn is_https_url(url: &str) -> bool {
    url.strip_prefix("https://").is_some_and(|rest| {
        !rest.is_empty() && !url.chars().any(|c| c.is_whitespace() || c.is_control())
    })
}

#[derive(Debug, PartialEq, Eq)]
enum LaunchPlan {
    /// `CreateProcessW` avec un chemin absolu : le processus hérite de l'élévation.
    Process {
        application: PathBuf,
        command_line: String,
    },
    /// Protocole, ouvert sans élévation par l'Explorateur.
    Unelevated { target: String },
}

fn plan_for(tool: &ToolItem) -> Option<LaunchPlan> {
    let target = resolve_launch_target(tool)?;
    build_plan(&target, tool.arguments, &paths::system_directory())
}

/// Fonction pure : `target` est un chemin absolu de confiance ou un protocole (« xxx: »).
fn build_plan(target: &str, arguments: &str, system_directory: &Path) -> Option<LaunchPlan> {
    if let Some(scheme) = target.strip_suffix(':') {
        // Deux caractères au moins : « C: » est un lecteur, pas un protocole.
        let valid = scheme.len() > 1
            && scheme
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "+-._".contains(c));
        return (valid && arguments.is_empty()).then(|| LaunchPlan::Unelevated {
            target: target.to_owned(),
        });
    }

    let path = Path::new(target);
    if !path.is_absolute() {
        return None;
    }
    let (application, mut command_line) =
        match path.extension()?.to_str()?.to_ascii_lowercase().as_str() {
            "exe" => (path.to_path_buf(), quote(path)?),
            "msc" => {
                let mmc = system_directory.join("mmc.exe");
                let command_line = format!("{} {}", quote(&mmc)?, quote(path)?);
                (mmc, command_line)
            }
            // Un applet ne reçoit pas d'arguments par cette voie.
            "cpl" if arguments.is_empty() => {
                let rundll32 = system_directory.join("rundll32.exe");
                let command_line = format!(
                    "{} {},Control_RunDLL {}",
                    quote(&rundll32)?,
                    quote(&system_directory.join("shell32.dll"))?,
                    quote(path)?
                );
                (rundll32, command_line)
            }
            _ => return None,
        };
    if !arguments.is_empty() {
        command_line.push(' ');
        command_line.push_str(arguments);
    }
    Some(LaunchPlan::Process {
        application,
        command_line,
    })
}

/// Entoure un chemin de guillemets. Un nom de fichier Windows ne peut pas en contenir : un tel
/// chemin est refusé, comme un chemin non Unicode.
fn quote(path: &Path) -> Option<String> {
    let path = path.to_str()?;
    (!path.contains(['"', '\0'])).then(|| format!("\"{path}\""))
}

/// Processus créé ; les handles sont fermés à la destruction.
struct Child {
    #[cfg_attr(not(test), expect(dead_code, reason = "gardé pour être fermé"))]
    process: Owned<windows::Win32::Foundation::HANDLE>,
    _thread: Owned<windows::Win32::Foundation::HANDLE>,
    #[cfg_attr(not(test), expect(dead_code, reason = "utile aux tests"))]
    id: u32,
}

fn create_process(application: &Path, command_line: &str) -> windows::core::Result<Child> {
    let application = HSTRING::from(application.as_os_str());
    // `CreateProcessW` peut modifier la ligne de commande : tampon dédié.
    let mut command_line: Vec<u16> = command_line.encode_utf16().chain([0]).collect();
    let directory = HSTRING::from(paths::system_directory().as_os_str());
    let environment = environment::child_block()?;
    let startup = STARTUPINFOW {
        cb: size_of::<STARTUPINFOW>() as u32,
        dwFlags: STARTF_USESHOWWINDOW,
        wShowWindow: SW_SHOWNORMAL.0 as u16,
        ..Default::default()
    };
    let mut information = PROCESS_INFORMATION::default();

    // SAFETY: chaînes et bloc d'environnement terminés par zéro et vivants pendant l'appel,
    // structures initialisées ; aucun handle n'est transmis à l'enfant.
    unsafe {
        CreateProcessW(
            &application,
            Some(PWSTR(command_line.as_mut_ptr())),
            None,
            None,
            false,
            CREATE_UNICODE_ENVIRONMENT | CREATE_NEW_CONSOLE,
            Some(environment.as_ptr().cast()),
            &directory,
            &startup,
            &mut information,
        )?;
    }

    // SAFETY: handles valides rendus par `CreateProcessW`, possédés une seule fois.
    let (process, thread) = unsafe {
        (
            Owned::new(information.hProcess),
            Owned::new(information.hThread),
        )
    };
    Ok(Child {
        process,
        _thread: thread,
        id: information.dwProcessId,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::availability::is_available;
    use crate::catalog;
    use crate::models::ToolCategory;
    use std::time::Duration;
    use windows::Win32::Foundation::WAIT_OBJECT_0;
    use windows::Win32::System::Threading::{GetExitCodeProcess, WaitForSingleObject};

    const SYSTEM: &str = r"C:\Windows\System32";

    fn command_line(target: &str, arguments: &str) -> Option<(String, String)> {
        match build_plan(target, arguments, Path::new(SYSTEM))? {
            LaunchPlan::Process {
                application,
                command_line,
            } => Some((application.to_string_lossy().into_owned(), command_line)),
            LaunchPlan::Unelevated { .. } => None,
        }
    }

    fn expect(application: &str, line: &str) -> Option<(String, String)> {
        Some((application.to_owned(), line.to_owned()))
    }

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
        let tool = ToolItem::new(
            "Absent",
            "Absent",
            ToolCategory::Systeme,
            "__admintoolbox_absent__.exe",
        );
        assert!(launch(&tool).is_err_and(|e| e.tool_name == "Absent"));
    }

    #[test]
    fn executable_avec_espaces_et_arguments() {
        let target = r"C:\Program Files\LAPS\AdmPwd.UI.exe";
        assert_eq!(
            command_line(target, ""),
            expect(target, r#""C:\Program Files\LAPS\AdmPwd.UI.exe""#)
        );
        assert_eq!(
            command_line(target, "/a b").map(|(_, line)| line),
            Some(r#""C:\Program Files\LAPS\AdmPwd.UI.exe" /a b"#.to_owned())
        );
    }

    #[test]
    fn console_mmc_et_applet() {
        assert_eq!(
            command_line(r"C:\Mon dossier\a b.MSC", ""),
            expect(
                r"C:\Windows\System32\mmc.exe",
                r#""C:\Windows\System32\mmc.exe" "C:\Mon dossier\a b.MSC""#
            )
        );
        assert_eq!(
            command_line(r"C:\Mon dossier\a b.cpl", ""),
            expect(
                r"C:\Windows\System32\rundll32.exe",
                r#""C:\Windows\System32\rundll32.exe" "C:\Windows\System32\shell32.dll",Control_RunDLL "C:\Mon dossier\a b.cpl""#
            )
        );
    }

    #[test]
    fn cibles_refusees() {
        for target in [
            r"C:\Windows\a.bat",
            r"C:\Windows\a.cmd",
            r"C:\Windows\a.lnk",
            r"C:\Windows\sans_extension",
            r"relatif\a.exe",
            "a.exe",
            "C:",
            "https://exemple.invalid",
            "C:\\a\"b.exe",
        ] {
            assert_eq!(build_plan(target, "", Path::new(SYSTEM)), None, "{target}");
        }
        assert_eq!(build_plan(r"C:\a.cpl", "x", Path::new(SYSTEM)), None);
        assert_eq!(build_plan("ms-settings:", "x", Path::new(SYSTEM)), None);
    }

    #[test]
    fn adresses_acceptees() {
        assert!(is_https_url(
            "https://github.com/pingoo78/AdminToolBox-Rust"
        ));
        for url in [
            "https://",
            "http://github.com",
            "file:///C:/a.exe",
            r"C:\a.exe",
            "https://a b",
            "ms-settings:",
        ] {
            assert!(!is_https_url(url), "{url}");
            assert!(open_url(url).is_err(), "{url}");
        }
    }

    /// Chaque outil disponible sur ce poste a un plan qui ne vise que des dossiers protégés.
    #[test]
    fn plans_du_catalogue() {
        let system = paths::system_directory();
        let protected = [
            paths::windows_directory(),
            paths::program_files(),
            paths::program_files_x86(),
        ];
        let is_protected =
            |path: &Path| path.is_absolute() && protected.iter().any(|root| path.starts_with(root));
        let profile = std::env::var_os("USERPROFILE").map(PathBuf::from);

        for tool in catalog::all() {
            if !is_available(tool) {
                println!("absent : {}", tool.name);
                continue;
            }
            let plan = plan_for(tool);
            println!("{} : {plan:?}", tool.name);
            match plan {
                Some(LaunchPlan::Unelevated { target }) => assert_eq!(target, tool.file_name),
                Some(LaunchPlan::Process {
                    application,
                    command_line,
                }) => {
                    assert!(is_protected(&application), "{}", tool.name);
                    if let Some(profile) = &profile {
                        assert!(!application.starts_with(profile), "{}", tool.name);
                    }
                    let prefix = format!("\"{}\"", application.display());
                    assert!(command_line.starts_with(&prefix), "{command_line}");
                    if tool.file_name.ends_with(".msc") {
                        assert_eq!(application, system.join("mmc.exe"));
                        let console = system.join(&*tool.file_name);
                        assert!(command_line.ends_with(&format!(" \"{}\"", console.display())));
                    } else if tool.file_name.ends_with(".cpl") {
                        assert_eq!(application, system.join("rundll32.exe"));
                        let applet = system.join(&*tool.file_name);
                        assert!(command_line.ends_with(&format!(" \"{}\"", applet.display())));
                    } else {
                        assert!(command_line.ends_with(tool.arguments), "{command_line}");
                    }
                }
                None => panic!("pas de plan pour {}", tool.name),
            }
        }
    }

    fn run(tool: &ToolItem) -> u32 {
        let Some(LaunchPlan::Process {
            application,
            command_line,
        }) = plan_for(tool)
        else {
            panic!("plan attendu");
        };
        let child = create_process(&application, &command_line).expect("création");
        // SAFETY: handle de processus valide tant que `child` vit.
        let wait = unsafe { WaitForSingleObject(*child.process, 20_000) };
        assert_eq!(wait, WAIT_OBJECT_0);
        let mut code = u32::MAX;
        // SAFETY: même handle, pointeur de sortie valide.
        unsafe { GetExitCodeProcess(*child.process, &mut code) }.expect("code de retour");
        code
    }

    fn command_prompt(arguments: &'static str) -> ToolItem {
        let mut tool = ToolItem::new("Test", "", ToolCategory::Consoles, "cmd.exe");
        tool.arguments = arguments;
        tool
    }

    /// Ouvre brièvement une console : à lancer à la main avec `--ignored`.
    #[test]
    #[ignore = "lance réellement un processus"]
    fn lance_un_processus_inoffensif() {
        assert!(launch(&command_prompt("/c exit")).is_ok());
        assert_eq!(run(&command_prompt("/c exit 7")), 7);
        // Le bloc d'environnement est bien reçu par l'enfant.
        assert_eq!(
            run(&command_prompt(
                "/c if defined SystemRoot (if defined Path exit 5)"
            )),
            5
        );
    }

    #[test]
    #[ignore = "ouvre réellement Windows Terminal"]
    fn lance_windows_terminal_du_paquet() {
        let marker = std::env::temp_dir().join(format!("atb-wt-{}.txt", std::process::id()));
        let arguments = format!("-w new cmd /c echo ok> \"{}\"", marker.display());
        let mut tool = catalog::all()
            .iter()
            .find(|tool| tool.file_name == "wt.exe")
            .expect("outil")
            .clone();
        tool.arguments = arguments.leak();
        assert_eq!(run(&tool), 0);
        std::thread::sleep(Duration::from_secs(5));
        let executed = marker.is_file();
        let _ = std::fs::remove_file(&marker);
        assert!(executed, "la commande n'a pas été exécutée");
    }

    /// La fenêtre de l'applet « Souris » est fermée par le test (processus qu'il a créé).
    #[test]
    #[ignore = "ouvre réellement un applet"]
    fn lance_un_applet() {
        let tool = ToolItem::new("Souris", "", ToolCategory::Systeme, "main.cpl");
        let Some(LaunchPlan::Process {
            application,
            command_line,
        }) = plan_for(&tool)
        else {
            panic!("plan attendu");
        };
        let child = create_process(&application, &command_line).expect("création");
        std::thread::sleep(Duration::from_secs(5));
        let listing = std::process::Command::new(paths::system_directory().join("tasklist.exe"))
            .args(["/v", "/fo", "list", "/fi", &format!("PID eq {}", child.id)])
            .output()
            .expect("tasklist");
        println!("{}", String::from_utf8_lossy(&listing.stdout));
        // SAFETY: handle du processus créé ci-dessus.
        unsafe { windows::Win32::System::Threading::TerminateProcess(*child.process, 0) }
            .expect("arrêt");
    }

    #[test]
    #[ignore = "ouvre réellement les Paramètres, à fermer à la main"]
    fn ouvre_un_protocole_sans_elevation() {
        assert!(unelevated::open("ms-settings:about").is_ok());
    }
}
