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

//! Catalogue statique des outils proposés.

use crate::availability::file_exists;
use crate::models::{ToolCategory, ToolItem};
use crate::paths;
use std::path::Path;
use std::sync::LazyLock;

use ToolCategory::{ActiveDirectory, Consoles, Reseau, Securite, Systeme};

static CATALOG: LazyLock<Vec<ToolItem>> = LazyLock::new(build);

pub fn all() -> &'static [ToolItem] {
    &CATALOG
}

/// Chemin de LAPS UI (legacy, AdmPwd.UI.exe) : Program Files (x64) ou, à défaut, Program Files (x86).
fn laps_ui_path() -> String {
    let in_folder = |folder: &Path| folder.join("LAPS").join("AdmPwd.UI.exe");
    let default = in_folder(&paths::program_files());
    let path = [default.clone(), in_folder(&paths::program_files_x86())]
        .into_iter()
        .find(|path| file_exists(path))
        .unwrap_or(default);
    path.to_string_lossy().into_owned()
}

fn build() -> Vec<ToolItem> {
    let settings_logo_path = paths::windows_directory()
        .join("ImmersiveControlPanel")
        .join("images")
        .join("logo.targetsize-48_altform-unplated.png")
        .to_string_lossy()
        .into_owned();
    let security_health_path = paths::system_directory()
        .join("SecurityHealthSystray.exe")
        .to_string_lossy()
        .into_owned();

    let tool = |name, description, category, file_name: &'static str| {
        ToolItem::new(name, description, category, file_name)
    };

    vec![
        // --- Système ---
        tool(
            "Registre",
            "Éditeur du Registre Windows",
            Systeme,
            "regedit.exe",
        ),
        tool(
            "Observateur d'événements",
            "Journaux d'événements Windows",
            Systeme,
            "eventvwr.msc",
        ),
        tool(
            "Gestionnaire des tâches",
            "Processus, performances, démarrage",
            Systeme,
            "taskmgr.exe",
        ),
        tool(
            "Gestionnaire de périphériques",
            "Matériel et pilotes",
            Systeme,
            "devmgmt.msc",
        ),
        tool(
            "Gestion de l'ordinateur",
            "Console de gestion regroupée",
            Systeme,
            "compmgmt.msc",
        ),
        tool("Services", "Services Windows", Systeme, "services.msc"),
        tool(
            "Stratégie de groupe locale",
            "Éditeur de la stratégie de groupe locale",
            Systeme,
            "gpedit.msc",
        ),
        tool(
            "Stratégie de sécurité locale",
            "Comptes, audit, droits utilisateur",
            Systeme,
            "secpol.msc",
        ),
        tool(
            "Utilisateurs et groupes locaux",
            "Comptes locaux de la machine",
            Systeme,
            "lusrmgr.msc",
        ),
        tool(
            "Gestion des disques",
            "Partitions et volumes",
            Systeme,
            "diskmgmt.msc",
        ),
        tool(
            "Planificateur de tâches",
            "Tâches planifiées",
            Systeme,
            "taskschd.msc",
        ),
        tool(
            "Moniteur de ressources",
            "CPU, mémoire, disque, réseau en direct",
            Systeme,
            "resmon.exe",
        ),
        tool(
            "Moniteur de performances",
            "Compteurs de performance",
            Systeme,
            "perfmon.exe",
        ),
        tool(
            "Configuration système",
            "Options et services au démarrage",
            Systeme,
            "msconfig.exe",
        ),
        tool(
            "Informations système",
            "Détails matériel, pilotes, composants",
            Systeme,
            "msinfo32.exe",
        ),
        tool(
            "Panneau de configuration",
            "Panneau de configuration classique",
            Systeme,
            "control.exe",
        ),
        // icon_image_path : l'icône embarquée dans SystemSettings.exe est un vieux pictogramme plat ;
        // on prend le vrai logo Fluent du paquet à la place.
        ToolItem {
            icon_image_path: Some(settings_logo_path),
            ..tool(
                "Paramètres Windows",
                "Nouvelle application Paramètres",
                Systeme,
                "ms-settings:",
            )
        },
        tool(
            "Propriétés système",
            "Nom d'ordinateur, matériel, protection système",
            Systeme,
            "sysdm.cpl",
        ),
        ToolItem {
            arguments: "sysdm.cpl,EditEnvironmentVariables",
            icon_file_name: Some("sysdm.cpl".into()),
            ..tool(
                "Variables d'environnement",
                "Édition des variables système/utilisateur",
                Systeme,
                "rundll32.exe",
            )
        },
        tool(
            "Nettoyage de disque",
            "Libère de l'espace disque",
            Systeme,
            "cleanmgr.exe",
        ),
        tool(
            "Gestion de l'impression",
            "Imprimantes, pilotes et files d'attente",
            Systeme,
            "printmanagement.msc",
        ),
        // --- Réseau ---
        tool(
            "Connexions réseau",
            "Cartes et connexions réseau",
            Reseau,
            "ncpa.cpl",
        ),
        tool(
            "Pare-feu Windows Defender",
            "Pare-feu avec fonctions avancées de sécurité",
            Reseau,
            "wf.msc",
        ),
        tool(
            "Partages et sessions",
            "Dossiers partagés et sessions actives",
            Reseau,
            "fsmgmt.msc",
        ),
        tool(
            "Gestion DNS",
            "Console DNS (nécessite RSAT)",
            Reseau,
            "dnsmgmt.msc",
        ),
        tool(
            "Gestion DHCP",
            "Console DHCP (nécessite RSAT)",
            Reseau,
            "dhcpmgmt.msc",
        ),
        // --- Sécurité ---
        tool(
            "Certificats (machine)",
            "Magasin de certificats de l'ordinateur",
            Securite,
            "certlm.msc",
        ),
        // icon_file_name : icône réelle de l'applet (trouvée via HKCR\CLSID\{D9EF8727-...}\DefaultIcon),
        // plutôt que celle générique de control.exe (une boîte à outils).
        ToolItem {
            arguments: "/name Microsoft.BitLockerDriveEncryption",
            icon_file_name: Some("fvecpl.dll".into()),
            ..tool(
                "BitLocker",
                "Chiffrement de lecteur",
                Securite,
                "control.exe",
            )
        },
        // icon_file_name : icône réelle du bouclier Sécurité Windows (auparavant réglée par erreur
        // sur control.exe, la même icône générique que "Panneau de configuration").
        ToolItem {
            icon_file_name: Some(security_health_path.into()),
            ..tool(
                "Sécurité Windows",
                "Windows Defender",
                Securite,
                "windowsdefender:",
            )
        },
        // --- Active Directory (RSAT) ---
        tool(
            "Utilisateurs et ordinateurs AD",
            "Comptes, groupes, unités d'organisation — nécessite RSAT",
            ActiveDirectory,
            "dsa.msc",
        ),
        tool(
            "Gestion des stratégies de groupe",
            "GPO du domaine — nécessite RSAT",
            ActiveDirectory,
            "gpmc.msc",
        ),
        tool(
            "Sites et services AD",
            "Topologie de réplication — nécessite RSAT",
            ActiveDirectory,
            "dssite.msc",
        ),
        tool(
            "Domaines et approbations AD",
            "Relations d'approbation entre domaines — nécessite RSAT",
            ActiveDirectory,
            "domain.msc",
        ),
        // Grisé si LAPS UI (legacy) n'est pas installé, comme les outils RSAT.
        ToolItem {
            unavailable_hint: Some(
                "Il nécessite LAPS UI (legacy, AdmPwd.UI.exe), à installer depuis le paquet LAPS de Microsoft.",
            ),
            ..ToolItem::new(
                "LAPS UI",
                "Mots de passe administrateur local (LAPS legacy)",
                ActiveDirectory,
                laps_ui_path(),
            )
        },
        // --- Consoles ---
        tool(
            "PowerShell",
            "Console PowerShell",
            Consoles,
            "powershell.exe",
        ),
        tool(
            "PowerShell ISE",
            "Éditeur de scripts PowerShell",
            Consoles,
            "powershell_ise.exe",
        ),
        tool(
            "Invite de commandes",
            "Invite de commandes classique",
            Consoles,
            "cmd.exe",
        ),
        // icon_package_family_name : le wt.exe résolu via PATH n'est qu'un stub App Execution Alias
        // sans icône propre ; on va chercher l'icône dans le vrai dossier d'installation MSIX.
        ToolItem {
            icon_package_family_name: Some("Microsoft.WindowsTerminal_8wekyb3d8bbwe"),
            ..tool(
                "Windows Terminal",
                "Terminal moderne à onglets (si installé)",
                Consoles,
                "wt.exe",
            )
        },
        tool(
            "Console MMC vierge",
            "Console de gestion Microsoft vierge",
            Consoles,
            "mmc.exe",
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn trente_neuf_outils_aux_noms_uniques() {
        assert_eq!(all().len(), 39);
        let names: HashSet<_> = all().iter().map(|t| t.name).collect();
        assert_eq!(names.len(), 39);
    }

    #[test]
    fn comptes_par_categorie() {
        let count = |category| all().iter().filter(|t| t.category == category).count();
        assert_eq!(count(Systeme), 21);
        assert_eq!(count(Reseau), 5);
        assert_eq!(count(Securite), 3);
        assert_eq!(count(ActiveDirectory), 5);
        assert_eq!(count(Consoles), 5);
    }
}
