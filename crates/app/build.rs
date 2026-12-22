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

fn main() {
    // DLL importées cherchées dans System32 seulement (LOAD_LIBRARY_SEARCH_SYSTEM32) : l'exécutable
    // étant élevé, une DLL piégée déposée à côté de lui ne doit jamais être chargée.
    println!("cargo:rustc-link-arg-bins=/DEPENDENTLOADFLAG:0x800");
    // Cette option ne vaut que pour les imports directs : netapi32, par exemple, chercherait encore
    // ses propres dépendances à côté de l'exécutable. Ces DLL sont donc chargées à la demande, une
    // fois la recherche restreinte par `restrict_dll_search`.
    for dll in [
        "dwmapi",
        "dwrite",
        "iphlpapi",
        "netapi32",
        "uiautomationcore",
        "uxtheme",
        "winhttp",
    ] {
        println!("cargo:rustc-link-arg-bins=/DELAYLOAD:{dll}.dll");
    }
    println!("cargo:rustc-link-arg-bins=delayimp.lib");

    let config = slint_build::CompilerConfiguration::new().with_style("fluent".into());
    slint_build::compile_with_config("ui/main.slint", config)
        .expect("compilation de l'interface Slint");

    // Icône, version et manifeste (élévation UAC) : uniquement dans l'exécutable final, sinon les
    // binaires de test exigeraient eux aussi une élévation.
    println!("cargo:rerun-if-changed=app.rc");
    println!("cargo:rerun-if-changed=app.manifest");
    println!("cargo:rerun-if-changed=../../assets/AppIcon.ico");
    embed_resource::compile_for("app.rc", ["AdminToolBox"], version_macros())
        .manifest_required()
        .expect("compilation des ressources Windows");
}

/// La version des propriétés de l'exécutable vient de Cargo.toml, seule source de vérité.
fn version_macros() -> [String; 2] {
    let version = env!("CARGO_PKG_VERSION");
    let numeric = version.split(['-', '+']).next().unwrap_or(version);
    [
        format!("APP_VERSION_NUMERIC={},0", numeric.replace('.', ",")),
        format!("APP_VERSION_TEXT=\"{version}\""),
    ]
}
