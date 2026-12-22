<div align="center">

<img src="assets/AppIcon.ico" width="96" alt="Logo AdminToolBox" />

# 🧰 AdminToolBox (Rust)

**La boîte à outils d'administration Windows : tous les raccourcis utiles, réunis dans une seule fenêtre.**

Consoles MMC, panneaux de configuration, PowerShell, outils Active Directory, LAPS... plus besoin de retenir le nom d'une commande ni de fouiller dans les menus Windows.

![Version](https://img.shields.io/badge/version-1.1.1-0F6CBD?style=for-the-badge)
![Windows](https://img.shields.io/badge/Windows-10%20%7C%2011-0078D4?style=for-the-badge&logo=windows11&logoColor=white)
![Rust](https://img.shields.io/badge/Rust-2024-CE422B?style=for-the-badge&logo=rust&logoColor=white)
![Slint](https://img.shields.io/badge/UI-Slint-2379F4?style=for-the-badge)
![Licence](https://img.shields.io/badge/licence-GPL%20v3-2E8B57?style=for-the-badge)

[📥 Télécharger](https://github.com/pingoo78/AdminToolBox-Rust/releases/latest) · [✨ Fonctionnalités](#-fonctionnalités) · [🧩 Outils](#-catégories-et-outils) · [📥 Installation](#-installation) · [🛠️ Compiler](#️-compilation-et-installateur)

</div>

---

## 📸 Aperçu

<div align="center">

<img src="docs/screenshots/main-light.png" alt="Vue principale, thème clair, favoris en tête" width="860" />

*Vue principale (thème clair) : informations du poste, favoris en tête, puis tous les outils. Les outils absents du poste (ici RSAT) sont grisés.*

<img src="docs/screenshots/main-dark.png" alt="Vue principale, thème sombre" width="860" />

*Le même écran en thème sombre.*

</div>

<table>
<tr>
<td align="center" width="50%">
<img src="docs/screenshots/compact.png" alt="Mode compact" /><br/>
<em>🪟 Mode compact : panneau réduit en icônes, informations empilées</em>
</td>
<td align="center" width="50%">
<img src="docs/screenshots/category-securite.png" alt="Catégorie Sécurité" /><br/>
<em>🛡️ Navigation par catégorie</em><br/><br/>
<img src="docs/screenshots/parametres.png" alt="Paramètres et à propos" /><br/>
<em>⚙️ Paramètres : thème et à propos</em>
</td>
</tr>
</table>

## 🚀 Pourquoi AdminToolBox ?

AdminToolBox est une application de bureau Windows (**Rust + Slint**) qui rassemble dans une interface unique, claire et réactive les outils système que les administrateurs lancent le plus souvent : consoles `.msc`, applets du panneau de configuration, protocoles `ms-settings:`, consoles PowerShell et Terminal...

Elle se lance toujours avec **élévation administrateur** (UAC), affiche un **résumé réseau/système** du poste en un coup d'œil, et s'adapte au redimensionnement de la fenêtre, jusqu'à un mode compact à la manière du Gestionnaire des tâches de Windows 11.

Ce projet est la réécriture en Rust de la [version .NET (WinUI 3) d'AdminToolBox](https://github.com/pingoo78/AdminToolBox). Les deux sont indépendantes et peuvent être [installées côte à côte](#-coexistence-avec-la-version-net).

## ✨ Fonctionnalités

| | |
|---|---|
| 🧩 **~40 outils, 5 catégories** | Système, Réseau, Sécurité, Active Directory, Consoles, chacun avec sa véritable icône Windows, extraite dynamiquement. |
| 🔎 **Recherche instantanée** | Filtre les outils par nom et description. |
| 💡 **Infobulles utiles** | Description de l'outil **et commande exacte** lancée, pour savoir ce qui s'exécute. |
| 🚦 **Détection de disponibilité** | Un outil absent (RSAT, LAPS...) est grisé, et un clic indique le prérequis à installer. |
| ⭐ **Favoris** | Une étoile épingle l'outil dans une section dédiée, en tête de « Tous ». |
| 🖥️ **Infos du poste** | Nom du poste, domaine / groupe de travail, utilisateur, adresses IP, passerelle, DNS, version et build de Windows. |
| 🔽 **Panneaux réductibles** | Une flèche réduit les infos du poste ; l'état est mémorisé, même après redémarrage. |
| 📐 **Interface adaptative** | Navigation étendue, compacte ou minimale selon la largeur de la fenêtre. |
| 🌗 **Thèmes** | Clair, sombre ou système, mémorisé entre les sessions. |
| 🔐 **Sécurité** | Élévation UAC, outils lancés par chemin absolu depuis des dossiers protégés, sans passer par le `PATH` ni par les associations de fichiers de l'utilisateur. Paramètres, Sécurité Windows et les liens web s'ouvrent sans droits administrateur. |
| 🔄 **Mises à jour** | Vérification au démarrage de la dernière release GitHub de ce dépôt (indépendante de la version .NET), statut visible dans les paramètres. |

## 🧩 Catégories et outils

<details>
<summary>⚙️ <strong>Système</strong> (21 outils)</summary>

| Outil | Description |
|---|---|
| Registre | Éditeur du Registre Windows |
| Observateur d'événements | Journaux d'événements Windows |
| Gestionnaire des tâches | Processus, performances, démarrage |
| Gestionnaire de périphériques | Matériel et pilotes |
| Gestion de l'ordinateur | Console de gestion regroupée |
| Services | Services Windows |
| Stratégie de groupe locale | Éditeur de la stratégie de groupe locale |
| Stratégie de sécurité locale | Comptes, audit, droits utilisateur |
| Utilisateurs et groupes locaux | Comptes locaux de la machine |
| Gestion des disques | Partitions et volumes |
| Planificateur de tâches | Tâches planifiées |
| Moniteur de ressources | CPU, mémoire, disque, réseau en direct |
| Moniteur de performances | Compteurs de performance |
| Configuration système | Options et services au démarrage |
| Informations système | Détails matériel, pilotes, composants |
| Panneau de configuration | Panneau de configuration classique |
| Paramètres Windows | Nouvelle application Paramètres |
| Propriétés système | Nom d'ordinateur, matériel, protection système |
| Variables d'environnement | Édition des variables système/utilisateur |
| Nettoyage de disque | Libère de l'espace disque |
| Gestion de l'impression | Imprimantes, pilotes et files d'attente |

</details>

<details>
<summary>🌐 <strong>Réseau</strong> (5 outils)</summary>

| Outil | Description |
|---|---|
| Connexions réseau | Cartes et connexions réseau |
| Pare-feu Windows Defender | Pare-feu avec fonctions avancées de sécurité |
| Partages et sessions | Dossiers partagés et sessions actives |
| Gestion DNS | Console DNS *(nécessite RSAT)* |
| Gestion DHCP | Console DHCP *(nécessite RSAT)* |

</details>

<details>
<summary>🛡️ <strong>Sécurité</strong> (3 outils)</summary>

| Outil | Description |
|---|---|
| Certificats (machine) | Magasin de certificats de l'ordinateur |
| BitLocker | Chiffrement de lecteur |
| Sécurité Windows | Windows Defender |

</details>

<details>
<summary>👥 <strong>Active Directory</strong> (5 outils, RSAT / LAPS requis)</summary>

| Outil | Description |
|---|---|
| Utilisateurs et ordinateurs AD | Comptes, groupes, unités d'organisation *(RSAT)* |
| Gestion des stratégies de groupe | GPO du domaine *(RSAT)* |
| Sites et services AD | Topologie de réplication *(RSAT)* |
| Domaines et approbations AD | Relations d'approbation entre domaines *(RSAT)* |
| LAPS UI | Mots de passe administrateur local, version legacy *(nécessite LAPS UI, `AdmPwd.UI.exe`)* |

</details>

<details>
<summary>⌨️ <strong>Consoles</strong> (5 outils)</summary>

| Outil | Description |
|---|---|
| PowerShell | Console PowerShell |
| PowerShell ISE | Éditeur de scripts PowerShell |
| Invite de commandes | Invite de commandes classique |
| Windows Terminal | Terminal moderne à onglets *(si installé)* |
| Console MMC vierge | Console de gestion Microsoft vierge |

</details>

## 📥 Installation

1. Téléchargez le fichier `AdminToolBox-Rust-x.y.z-win-x64.msi` depuis la page des [**Releases**](https://github.com/pingoo78/AdminToolBox-Rust/releases/latest).
2. Lancez-le et suivez l'assistant (installation dans `Program Files\AdminToolBox-Rust`, raccourci **AdminToolBox (Rust)** dans le menu Démarrer).
3. Démarrez **AdminToolBox (Rust)** : une invite UAC apparaît, c'est normal.

**Prérequis :** Windows 10 ou 11, x64. L'application tient en un seul exécutable et ne demande aucun runtime (ni .NET, ni redistribuable Visual C++).

## 🛠️ Compilation et installateur

**Prérequis de développement :**

- [rustup](https://rustup.rs/) avec la chaîne **stable MSVC** (`stable-x86_64-pc-windows-msvc`), à jour ;
- [Visual Studio](https://visualstudio.microsoft.com/fr/downloads/) ou les Build Tools, avec les composants **Outils C++ x64** (MSVC) et **SDK Windows** (édition de liens et compilation des ressources).

```powershell
git clone https://github.com/pingoo78/AdminToolBox-Rust.git
cd AdminToolBox-Rust
rustup default stable-x86_64-pc-windows-msvc
cargo build --release --locked
```

L'exécutable est généré dans `target\release\AdminToolBox.exe`. Son manifeste exige les droits administrateur : lancez-le depuis l'Explorateur ou depuis un terminal déjà élevé (`cargo run` depuis un terminal standard échoue).

### 🧪 Tests

```powershell
cargo test --workspace
```

Les tests portent surtout sur la logique métier (crate `admintoolbox-core`). Ils se lancent sans élévation. Certains interrogent le Windows du poste (dossiers système, présence d'outils).

### 💿 Installateur (.msi)

L'installateur nécessite en plus le [SDK .NET](https://dotnet.microsoft.com/download) (uniquement pour installer l'outil WiX) :

```powershell
dotnet tool install --global wix --version 5.0.2
wix extension add -g WixToolset.UI.wixext/5.0.2
.\installer\build.ps1
```

Le script compile en `release` pour x64, lit la version dans `Cargo.toml`, puis produit `installer\AdminToolBox-Rust-<version>-win-x64.msi`. Il respecte la variable `CARGO_TARGET_DIR`. Compilant avec `--target x86_64-pc-windows-msvc`, il place l'exécutable sous `target\x86_64-pc-windows-msvc\release\`.

> La version 5.x de WiX est utilisée volontairement : la v7 impose l'acceptation d'un « Open Source Maintenance Fee » (EULA) avant utilisation.

## 💾 Préférences

Le thème, les favoris et l'état des panneaux réduits sont enregistrés en JSON dans `%LocalAppData%\AdminToolBox-Rust\settings.json`.

Au premier lancement, les préférences de la version .NET (`%LocalAppData%\AdminToolBox\settings.json`) sont importées si elles existent. Ce fichier est uniquement lu, jamais modifié. Ensuite, chaque version gère ses préférences de son côté.

## 🤝 Coexistence avec la version .NET

L'installateur de la version Rust ne remplace ni ne désinstalle la version .NET :

| | Version .NET | Version Rust |
|---|---|---|
| Nom du produit | AdminToolBox | AdminToolBox (Rust) |
| Dossier d'installation | `Program Files\AdminToolBox` | `Program Files\AdminToolBox-Rust` |
| Menu Démarrer | AdminToolBox | AdminToolBox (Rust) |
| Préférences | `%LocalAppData%\AdminToolBox` | `%LocalAppData%\AdminToolBox-Rust` |
| Mises à jour | [Releases AdminToolBox](https://github.com/pingoo78/AdminToolBox/releases) | [Releases AdminToolBox-Rust](https://github.com/pingoo78/AdminToolBox-Rust/releases) |
| Clé de registre | `HKCU\Software\AdminToolBox` | `HKCU\Software\AdminToolBox-Rust` |

Chacune a son propre `UpgradeCode` MSI : les mises à jour et désinstallations de l'une n'affectent pas l'autre.

## 🧱 Stack technique

- **Rust** (édition 2024), workspace Cargo de deux crates : logique métier et interface
- Interface **Slint** (style Fluent, rendu logiciel)
- API Windows via la crate [`windows`](https://crates.io/crates/windows)
- Icônes extraites nativement des exécutables et DLL Windows
- Préférences en JSON local sous `%LocalAppData%\AdminToolBox-Rust`
- Installateur **MSI** généré avec **WiX Toolset v5**

## 📁 Structure du projet

```
AdminToolBox-Rust/
├── assets/          Icône de l'application
├── crates/
│   ├── core/        Logique métier (catalogue, disponibilité, lancement, icônes, infos système, paramètres, mises à jour)
│   └── app/         Interface Slint (ui/), point d'entrée (src/), manifeste UAC et ressources Windows
├── docs/            Captures d'écran du README
├── installer/       Source WiX, texte de la licence et script de génération du MSI
├── Cargo.toml       Workspace et version du produit
└── Cargo.lock       Versions exactes des dépendances
```

## 📄 Licence

AdminToolBox est distribué sous licence [**GNU GPL v3**](LICENSE) : libre d'utilisation, de modification et de redistribution, à condition que tout dérivé distribué reste lui aussi sous GPL v3. Le logiciel est fourni sans aucune garantie.

## 👤 Auteur

**Alexandre ARMENIAN** · [github.com/pingoo78](https://github.com/pingoo78)
