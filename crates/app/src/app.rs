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

//! État de l'application, rappels de l'interface et chargements en arrière-plan.

use std::cell::RefCell;
use std::rc::Rc;

use admintoolbox_core::filter;
use admintoolbox_core::icons::{self, IconImage};
use admintoolbox_core::models::{ToolCategory, ToolItem};
use admintoolbox_core::settings::{AppSettings, ThemePreference};
use admintoolbox_core::system_info::SystemInfo;
use admintoolbox_core::theme::{AccentColors, Rgb};
use admintoolbox_core::update_check::UpdateStatus;
use admintoolbox_core::{
    app_info, availability, catalog, launcher, paths, system_info, theme, update_check,
};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use slint::{ComponentHandle, Image, Model, ModelRc, Rgba8Pixel, SharedPixelBuffer, VecModel};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::w;

use crate::{FocusRequest, InfoData, MainWindow, Theme, ToolData, titlebar};

const SETTINGS_PAGE: i32 = 6;

struct State {
    settings: AppSettings,
    /// Faux quand les préférences ont été forcées pour le développement : rien n'est écrit.
    persist: bool,
    /// Vide tant que la disponibilité des outils n'est pas connue.
    tools: &'static [ToolItem],
    available: Vec<bool>,
    /// Conservées pour que filtrage et favoris ne rechargent jamais les icônes.
    icons: Vec<Image>,
    category: Option<ToolCategory>,
    search: String,
    favorites_model: Rc<VecModel<ToolData>>,
    tools_model: Rc<VecModel<ToolData>>,
    /// Outil dont la carte a ouvert le dialogue, pour lui rendre le focus.
    opener: Option<usize>,
}

impl State {
    fn save(&self) {
        if self.persist {
            self.settings.save();
        }
    }

    fn card(&self, index: usize) -> ToolData {
        let tool = &self.tools[index];
        let available = self.available.get(index).copied().unwrap_or(false);
        ToolData {
            index: index as i32,
            name: tool.name.into(),
            tooltip: tool.tooltip(available).into(),
            icon: self.icons.get(index).cloned().unwrap_or_default(),
            available,
            favorite: self.settings.is_favorite(tool.name),
        }
    }

    /// Reconstruit les deux grilles selon la catégorie, la recherche et les favoris.
    fn refresh(&self) {
        if self.tools.is_empty() {
            return;
        }
        let result = filter::apply(self.tools, self.category, &self.search, |name| {
            self.settings.is_favorite(name)
        });
        let cards = |indices: &[usize]| indices.iter().map(|&i| self.card(i)).collect::<Vec<_>>();
        self.favorites_model.set_vec(cards(&result.favorites));
        self.tools_model.set_vec(cards(&result.tools));
    }

    /// Indices affichés, favoris puis autres.
    fn shown(&self) -> (Vec<usize>, Vec<usize>) {
        let indices =
            |model: &VecModel<ToolData>| model.iter().map(|card| card.index as usize).collect();
        (indices(&self.favorites_model), indices(&self.tools_model))
    }

    /// Bascule un favori et renvoie l'outil à qui rendre le focus : le même, ou le plus proche
    /// s'il n'est plus affiché.
    fn toggle_favorite(&mut self, index: usize) -> Option<usize> {
        let tool = self.tools.get(index)?;
        let position = |(favorites, tools): &(Vec<usize>, Vec<usize>)| {
            favorites.iter().chain(tools).position(|&i| i == index)
        };
        let before = position(&self.shown()).unwrap_or(0);
        self.settings.toggle_favorite(tool.name);
        self.save();
        self.refresh();

        let after = self.shown();
        if position(&after).is_some() {
            return Some(index);
        }
        let all: Vec<usize> = after.0.into_iter().chain(after.1).collect();
        all.get(before).or(all.last()).copied()
    }

    fn set_icon(&mut self, index: usize, icon: Image) {
        let Some(slot) = self.icons.get_mut(index) else {
            return;
        };
        *slot = icon.clone();
        for model in [&self.favorites_model, &self.tools_model] {
            for row in 0..model.row_count() {
                if let Some(mut card) = model.row_data(row)
                    && card.index == index as i32
                {
                    card.icon = icon.clone();
                    model.set_row_data(row, card);
                }
            }
        }
    }
}

thread_local! {
    static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
}

/// Accès à l'état, sur le thread d'interface. Ne pas rappeler depuis la fermeture.
fn with_state<R>(f: impl FnOnce(&mut State) -> R) -> Option<R> {
    STATE.with_borrow_mut(|state| state.as_mut().map(f))
}

fn theme_index(theme: ThemePreference) -> i32 {
    match theme {
        ThemePreference::Default => 0,
        ThemePreference::Light => 1,
        ThemePreference::Dark => 2,
    }
}

fn category(index: i32) -> Option<ToolCategory> {
    match index {
        1 => Some(ToolCategory::Systeme),
        2 => Some(ToolCategory::Reseau),
        3 => Some(ToolCategory::Securite),
        4 => Some(ToolCategory::ActiveDirectory),
        5 => Some(ToolCategory::Consoles),
        _ => None,
    }
}

/// Prépare l'interface avant son affichage.
pub fn setup(ui: &MainWindow) {
    let settings = AppSettings::load();
    #[cfg(debug_assertions)]
    let (settings, persist) = dev::override_settings(settings);
    #[cfg(not(debug_assertions))]
    let persist = true;

    let favorites_model = Rc::new(VecModel::default());
    let tools_model = Rc::new(VecModel::default());
    ui.set_favorites(ModelRc::from(favorites_model.clone()));
    ui.set_tools(ModelRc::from(tools_model.clone()));

    // « Segoe Fluent Icons » n'existe pas sous Windows 10.
    if !paths::windows_directory()
        .join(r"Fonts\SegoeIcons.ttf")
        .is_file()
    {
        ui.global::<Theme>()
            .set_icon_font("Segoe MDL2 Assets".into());
    }

    ui.set_info_collapsed(settings.info_panels_collapsed);
    ui.set_theme_index(theme_index(settings.theme));
    ui.invoke_apply_theme(theme_index(settings.theme));
    ui.set_version(app_info::VERSION.into());
    ui.set_build_date(app_info::build_date().into());
    ui.set_update_status("Vérification des mises à jour...".into());

    STATE.set(Some(State {
        settings,
        persist,
        tools: &[],
        available: Vec::new(),
        icons: Vec::new(),
        category: None,
        search: String::new(),
        favorites_model,
        tools_model,
        opener: None,
    }));

    titlebar::set_ui(ui);
    connect(ui);
    load_in_background(ui);
}

/// À appeler une fois la fenêtre demandée : les actions s'exécutent au premier tour de boucle.
pub fn after_show(ui: &MainWindow) {
    let weak = ui.as_weak();
    let _ = slint::invoke_from_event_loop(move || {
        let Some(ui) = weak.upgrade() else {
            return;
        };
        if let Ok(handle) = ui.window().window_handle().window_handle()
            && let RawWindowHandle::Win32(win32) = handle.as_raw()
        {
            titlebar::attach(win32.hwnd.get());
        }
        sync_chrome(&ui);
        ui.invoke_focus_search();
        #[cfg(debug_assertions)]
        dev::apply_view(&ui);
    });
}

fn sync_chrome(ui: &MainWindow) {
    titlebar::set_geometry(titlebar::Geometry {
        hamburger: ui.get_hamburger_visible(),
        search_x: ui.get_search_x(),
        search_y: ui.get_search_y(),
        search_width: ui.get_search_width(),
    });
    titlebar::set_dark(ui.get_dark());
}

fn connect(ui: &MainWindow) {
    let weak = ui.as_weak();
    ui.on_chrome_changed(move || {
        if let Some(ui) = weak.upgrade() {
            sync_chrome(&ui);
        }
    });

    ui.on_category_selected(|index| {
        if index != SETTINGS_PAGE {
            with_state(|state| {
                state.category = category(index);
                state.refresh();
            });
        }
    });

    ui.on_search_edited(|text| {
        with_state(|state| {
            state.search = text.to_string();
            state.refresh();
        });
    });

    let weak = ui.as_weak();
    ui.on_favorite_toggled(move |index, keyboard| {
        let target = with_state(|state| state.toggle_favorite(index as usize)).flatten();
        if let (true, Some(ui), Some(target)) = (keyboard, weak.upgrade(), target) {
            request_focus(&ui, target, true, true, true);
        }
    });

    let weak = ui.as_weak();
    ui.on_tool_navigate(move |index, direction, columns| {
        let target = with_state(|state| {
            let (favorites, tools) = state.shown();
            neighbor(
                &favorites,
                &tools,
                index as usize,
                direction,
                columns as usize,
            )
        })
        .flatten();
        if let (Some(ui), Some(target)) = (weak.upgrade(), target) {
            request_focus(&ui, target, false, true, false);
        }
    });

    let weak = ui.as_weak();
    ui.on_info_toggled(move || {
        let collapsed = with_state(|state| {
            state.settings.info_panels_collapsed = !state.settings.info_panels_collapsed;
            state.save();
            state.settings.info_panels_collapsed
        });
        if let (Some(ui), Some(collapsed)) = (weak.upgrade(), collapsed) {
            ui.set_info_collapsed(collapsed);
        }
    });

    let weak = ui.as_weak();
    ui.on_theme_selected(move |index| {
        let theme = match index {
            1 => ThemePreference::Light,
            2 => ThemePreference::Dark,
            _ => ThemePreference::Default,
        };
        with_state(|state| {
            state.settings.theme = theme;
            state.save();
        });
        if let Some(ui) = weak.upgrade() {
            ui.set_theme_index(index);
            ui.invoke_apply_theme(index);
        }
    });

    let weak = ui.as_weak();
    ui.on_tool_activated(move |index, keyboard| {
        if let Some(ui) = weak.upgrade() {
            activate(&ui, index as usize, keyboard);
        }
    });

    let weak = ui.as_weak();
    ui.on_dialog_closed(move || {
        if let Some(ui) = weak.upgrade() {
            ui.set_dialog_open(false);
            if let Some(Some(index)) = with_state(|state| state.opener.take()) {
                request_focus(&ui, index, false, ui.get_dialog_keyboard(), false);
            }
        }
    });

    ui.on_open_link(|| {
        // SAFETY : chaînes littérales terminées par un zéro, sans fenêtre parente.
        unsafe {
            ShellExecuteW(
                None,
                w!("open"),
                w!("https://github.com/pingoo78/AdminToolBox-Rust"),
                None,
                None,
                SW_SHOWNORMAL,
            );
        }
    });

    ui.on_minimize(titlebar::minimize);
    ui.on_maximize(titlebar::toggle_maximize);
    ui.on_close_window(titlebar::close);
}

/// Un seul dialogue à la fois : les demandes suivantes sont ignorées.
fn show_dialog(ui: &MainWindow, title: &str, message: &str) {
    if ui.get_dialog_open() {
        return;
    }
    ui.set_dialog_title(title.into());
    ui.set_dialog_message(message.into());
    ui.set_dialog_open(true);
}

fn unavailable_message(tool: &ToolItem) -> String {
    format!(
        "« {} » n'est pas installé sur ce poste. {}",
        tool.name,
        tool.unavailable_hint
            .unwrap_or("Les outils Active Directory nécessitent souvent RSAT.")
    )
}

fn request_focus(ui: &MainWindow, index: usize, star: bool, ring: bool, down_only: bool) {
    let request = ui.global::<FocusRequest>();
    request.set_star(star);
    request.set_ring(ring);
    request.set_down_only(down_only);
    request.set_tool(index as i32);
}

/// Carte voisine dans les deux grilles (0 gauche, 1 droite, 2 haut, 3 bas). Aux bords d'une
/// section, on passe dans l'autre ; `None` au début ou à la fin de l'ensemble.
fn neighbor(
    favorites: &[usize],
    tools: &[usize],
    current: usize,
    direction: i32,
    columns: usize,
) -> Option<usize> {
    let columns = columns.max(1);
    let (section, other, in_favorites) = match favorites.iter().position(|&i| i == current) {
        Some(_) => (favorites, tools, true),
        None => (tools, favorites, false),
    };
    let position = section.iter().position(|&i| i == current)?;
    let column = position % columns;
    let next_section = || in_favorites.then_some(other);
    let previous_section = || (!in_favorites && !other.is_empty()).then_some(other);

    match direction {
        0 => match position.checked_sub(1) {
            Some(left) => section.get(left),
            None => previous_section().and_then(<[usize]>::last),
        },
        1 => section
            .get(position + 1)
            .or_else(|| next_section()?.first()),
        2 => match position.checked_sub(columns) {
            Some(up) => section.get(up),
            None => previous_section().and_then(|previous| {
                let last_row = (previous.len() - 1) / columns * columns;
                previous.get((last_row + column).min(previous.len() - 1))
            }),
        },
        3 => section.get(position + columns).or_else(|| {
            // Une dernière ligne incomplète reste atteignable.
            if position / columns < (section.len() - 1) / columns {
                section.last()
            } else {
                let next = next_section()?;
                next.get(column.min(next.len().checked_sub(1)?))
            }
        }),
        _ => None,
    }
    .copied()
}

fn activate(ui: &MainWindow, index: usize, keyboard: bool) {
    if ui.get_dialog_open() {
        return;
    }
    // L'emprunt de l'état est rendu avant le lancement, qui peut pomper des messages.
    let Some(Some((tool, available))) = with_state(|state| {
        let tool = state.tools.get(index)?;
        Some((tool, state.available.get(index).copied().unwrap_or(false)))
    }) else {
        return;
    };

    let failure = if !available {
        Some(("Outil indisponible", unavailable_message(tool)))
    } else {
        launcher::launch(tool)
            .err()
            .map(|error| ("Erreur de lancement", error.to_string()))
    };
    if let Some((title, message)) = failure
        && !ui.get_dialog_open()
    {
        with_state(|state| state.opener = Some(index));
        ui.set_dialog_keyboard(keyboard);
        show_dialog(ui, title, &message);
    }
}

/// Lance un thread détaché ; un échec de création ne doit jamais fermer l'application.
fn spawn(name: &str, work: impl FnOnce() + Send + 'static) {
    let _ = std::thread::Builder::new().name(name.into()).spawn(work);
}

fn load_in_background(ui: &MainWindow) {
    let weak = ui.as_weak();
    spawn("outils", move || {
        let tools = catalog::all();
        let available: Vec<bool> = tools.iter().map(availability::is_available).collect();
        let _ = slint::invoke_from_event_loop(move || {
            with_state(|state| {
                state.tools = tools;
                state.icons = vec![Image::default(); tools.len()];
                state.available = available;
                state.refresh();
            });
        });
        // Les événements restant ordonnés, les outils sont en place avant la première icône.
        icons::with_sta(|| {
            for (index, tool) in tools.iter().enumerate() {
                if let Some(icon) = icons::icon_for_tool(tool) {
                    let _ = slint::invoke_from_event_loop(move || {
                        let image = to_image(&icon);
                        with_state(|state| state.set_icon(index, image));
                    });
                }
            }
        });
    });

    let weak_info = weak.clone();
    spawn("systeme", move || {
        let info = system_info::snapshot();
        #[cfg(debug_assertions)]
        let info = dev::override_info(info);
        let _ = weak_info.upgrade_in_event_loop(move |ui| show_system_info(&ui, &info));
    });

    let weak_update = weak.clone();
    spawn("mise-a-jour", move || {
        let status = update_check::check(app_info::VERSION);
        let _ = weak_update.upgrade_in_event_loop(move |ui| {
            let text = match status {
                UpdateStatus::Available(v) => format!("Nouvelle version disponible : v{v}"),
                UpdateStatus::UpToDate => "Vous utilisez la dernière version.".to_owned(),
                UpdateStatus::Unknown => {
                    "Impossible de vérifier les mises à jour (dépôt privé ou hors ligne)."
                        .to_owned()
                }
            };
            ui.set_update_status(text.into());
        });
    });

    spawn("accent", move || {
        let colors = theme::accent_colors();
        let _ = weak.upgrade_in_event_loop(move |ui| apply_accent(&ui, colors));
    });
}

fn to_image(icon: &IconImage) -> Image {
    let expected = icon.width as usize * icon.height as usize * 4;
    if expected == 0 || icon.rgba.len() != expected {
        return Image::default();
    }
    let buffer =
        SharedPixelBuffer::<Rgba8Pixel>::clone_from_slice(&icon.rgba, icon.width, icon.height);
    Image::from_rgba8(buffer)
}

fn apply_accent(ui: &MainWindow, colors: AccentColors) {
    let color = |Rgb(r, g, b): Rgb| slint::Color::from_rgb_u8(r, g, b);
    let theme = ui.global::<Theme>();
    theme.set_accent(color(colors.base));
    theme.set_accent_on_light(color(colors.text_on_light));
    theme.set_accent_on_dark(color(colors.text_on_dark));
}

fn show_system_info(ui: &MainWindow, info: &SystemInfo) {
    let item = |glyph: char, label: &str, value: &str| InfoData {
        glyph: glyph.to_string().into(),
        label: label.into(),
        value: value.into(),
    };
    let model = |items: Vec<InfoData>| ModelRc::new(VecModel::from(items));

    ui.set_left_info(model(vec![
        item('\u{E7F8}', "Poste", &info.host_name),
        item(
            '\u{EC08}',
            "Domaine / groupe de travail",
            &info.domain_or_workgroup,
        ),
        item('\u{E77B}', "Utilisateur", &info.user_name),
        item('\u{E713}', "Système", &info.os_version),
    ]));
    ui.set_right_info(model(vec![
        item('\u{E968}', "Adresse(s) IP", &info.ipv4_addresses),
        item('\u{EBD2}', "Passerelle", &info.default_gateway),
        item('\u{E774}', "DNS", &info.dns_servers),
    ]));
}

/// États forcés pour le contrôle visuel, dans les seules constructions de débogage.
///
/// `ATB_DEV="theme=dark;favorites=Services|Registre;collapsed;view=settings"` ; les vues sont
/// `settings`, `overlay`, `dialog`, `launch-error` et `category=N` ;
/// `demo` affiche un poste fictif. Aucune préférence n'est alors écrite.
#[cfg(debug_assertions)]
mod dev {
    use super::*;

    fn options() -> Option<Vec<(String, String)>> {
        let value = std::env::var("ATB_DEV").ok()?;
        Some(
            value
                .split(';')
                .map(|part| {
                    let (key, value) = part.split_once('=').unwrap_or((part, ""));
                    (key.to_owned(), value.to_owned())
                })
                .collect(),
        )
    }

    pub(super) fn override_settings(mut settings: AppSettings) -> (AppSettings, bool) {
        let Some(options) = options() else {
            return (settings, true);
        };
        settings = AppSettings {
            theme: settings.theme,
            ..AppSettings::default()
        };
        for (key, value) in options {
            match key.as_str() {
                "theme" => {
                    settings.theme = match value.as_str() {
                        "light" => ThemePreference::Light,
                        "dark" => ThemePreference::Dark,
                        _ => ThemePreference::Default,
                    }
                }
                "favorites" => settings.favorites = value.split('|').map(str::to_owned).collect(),
                "collapsed" => settings.info_panels_collapsed = true,
                _ => {}
            }
        }
        (settings, false)
    }

    /// Données fictives pour les captures d'écran publiées (`demo`).
    pub(super) fn override_info(info: SystemInfo) -> SystemInfo {
        if !options().is_some_and(|options| options.iter().any(|(key, _)| key == "demo")) {
            return info;
        }
        SystemInfo {
            host_name: "PC-ADMIN01".into(),
            domain_or_workgroup: "WORKGROUP".into(),
            user_name: "administrateur".into(),
            ipv4_addresses: "192.168.1.20\n10.0.0.5".into(),
            default_gateway: "192.168.1.1".into(),
            dns_servers: "192.168.1.10".into(),
            ..info
        }
    }

    pub(super) fn apply_view(ui: &MainWindow) {
        for (key, value) in options().unwrap_or_default() {
            match (key.as_str(), value.as_str()) {
                ("view", "settings") => ui.set_selected(SETTINGS_PAGE),
                ("view", "overlay") => ui.set_overlay_open(true),
                ("view", "dialog") => show_dialog(
                    ui,
                    "Outil indisponible",
                    "« Utilisateurs et ordinateurs AD » n'est pas installé sur ce poste. Les outils \
                     Active Directory nécessitent souvent RSAT.",
                ),
                ("view", "launch-error") => show_dialog(
                    ui,
                    "Erreur de lancement",
                    &launcher::LaunchError {
                        tool_name: "Gestionnaire des tâches",
                    }
                    .to_string(),
                ),
                ("category", index) => {
                    if let Ok(index) = index.parse::<i32>() {
                        ui.set_selected(index);
                        // Les outils arrivent d'un autre thread : le filtre s'appliquera alors.
                        with_state(|state| {
                            state.category = category(index);
                            state.refresh();
                        });
                    }
                }
                _ => {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::neighbor;

    const FAVORITES: [usize; 3] = [10, 11, 12];
    const TOOLS: [usize; 5] = [0, 1, 2, 3, 4];

    fn go(current: usize, direction: i32) -> Option<usize> {
        neighbor(&FAVORITES, &TOOLS, current, direction, 2)
    }

    #[test]
    fn gauche_et_droite_traversent_les_sections() {
        assert_eq!(go(12, 1), Some(0));
        assert_eq!(go(0, 0), Some(12));
        assert_eq!(go(10, 0), None);
        assert_eq!(go(4, 1), None);
    }

    #[test]
    fn haut_et_bas_gardent_la_colonne() {
        assert_eq!(go(10, 3), Some(12));
        assert_eq!(go(11, 3), Some(12), "dernière ligne incomplète");
        assert_eq!(go(12, 3), Some(0));
        assert_eq!(go(0, 2), Some(12));
        assert_eq!(go(1, 2), Some(12));
        assert_eq!(go(3, 3), Some(4));
        assert_eq!(go(4, 3), None);
        assert_eq!(go(10, 2), None);
    }

    #[test]
    fn une_seule_section_ou_outil_absent() {
        assert_eq!(neighbor(&[], &TOOLS, 0, 2, 2), None);
        assert_eq!(neighbor(&FAVORITES, &[], 12, 3, 2), None);
        assert_eq!(neighbor(&FAVORITES, &[], 12, 1, 2), None);
        assert_eq!(neighbor(&[], &TOOLS, 99, 1, 2), None);
    }
}
