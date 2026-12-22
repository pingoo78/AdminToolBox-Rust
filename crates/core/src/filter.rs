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

//! Filtrage, tri et répartition favoris / autres.

use std::cmp::Ordering;

use windows::Win32::Globalization::{
    CSTR_EQUAL, CSTR_GREATER_THAN, CSTR_LESS_THAN, CompareStringEx, SORT_STRINGSORT,
};
use windows::core::PCWSTR;

use crate::models::{ToolCategory, ToolItem};

/// Indices dans la liste d'outils fournie, triés par nom selon la culture de l'utilisateur.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct FilterResult {
    /// Toujours vide quand une catégorie est sélectionnée.
    pub favorites: Vec<usize>,
    pub tools: Vec<usize>,
}

pub fn apply(
    tools: &[ToolItem],
    category: Option<ToolCategory>,
    search: &str,
    is_favorite: impl Fn(&str) -> bool,
) -> FilterResult {
    let needle = (!search.trim().is_empty()).then(|| fold_case(search));

    let mut matches: Vec<(usize, Vec<u16>)> = tools
        .iter()
        .enumerate()
        .filter(|(_, tool)| category.is_none_or(|c| tool.category == c))
        .filter(|(_, tool)| {
            needle.as_deref().is_none_or(|needle| {
                fold_case(tool.name).contains(needle)
                    || fold_case(tool.description).contains(needle)
            })
        })
        .map(|(index, tool)| (index, tool.name.encode_utf16().collect()))
        .collect();
    // `sort_by` est stable, comme OrderBy.
    matches.sort_by(|a, b| compare_names(&a.1, &b.1));

    let (favorites, others) = matches
        .into_iter()
        .map(|(index, _)| index)
        .partition(|&index| category.is_none() && is_favorite(tools[index].name));

    FilterResult {
        favorites,
        tools: others,
    }
}

/// Mise en majuscules caractère par caractère, comme OrdinalIgnoreCase : les accents restent
/// significatifs et la longueur n'est jamais modifiée (« ß » reste « ß »).
fn fold_case(text: &str) -> String {
    text.chars()
        .map(|c| {
            // Le i sans point ne correspond pas à « I » en comparaison ordinale .NET.
            if c == 'ı' {
                return c;
            }
            let mut upper = c.to_uppercase();
            match (upper.next(), upper.next()) {
                (Some(single), None) => single,
                _ => c,
            }
        })
        .collect()
}

/// Comparaison linguistique de la culture utilisateur. SORT_STRINGSORT traite traits d'union et
/// apostrophes comme des symboles, à la manière d'ICU utilisé par .NET.
fn compare_names(a: &[u16], b: &[u16]) -> Ordering {
    // SAFETY : les tranches portent leur longueur ; nom de paramètres régionaux nul = utilisateur.
    let result =
        unsafe { CompareStringEx(PCWSTR::null(), SORT_STRINGSORT, a, b, None, None, None) };
    match result {
        CSTR_LESS_THAN => Ordering::Less,
        CSTR_EQUAL => Ordering::Equal,
        CSTR_GREATER_THAN => Ordering::Greater,
        // Échec de l'API : ordre binaire.
        _ => a.cmp(b),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tool(name: &'static str, description: &'static str, category: ToolCategory) -> ToolItem {
        ToolItem::new(name, description, category, "x.exe")
    }

    fn sample() -> Vec<ToolItem> {
        vec![
            tool("Zone", "Fuseaux", ToolCategory::Systeme),
            tool("Éditeur", "Registre Windows", ToolCategory::Systeme),
            tool("Disques", "Gestion des données", ToolCategory::Securite),
            tool("Ferme", "ping", ToolCategory::Reseau),
        ]
    }

    #[test]
    fn accented_names_sort_with_their_letter() {
        let result = apply(&sample(), None, "", |_| false);
        assert_eq!(result.tools, [2, 1, 3, 0]);
        assert!(result.favorites.is_empty());
    }

    #[test]
    fn search_ignores_case_but_not_accents() {
        let tools = sample();
        assert_eq!(apply(&tools, None, "éDITEUR", |_| false).tools, [1]);
        assert!(apply(&tools, None, "editeur", |_| false).tools.is_empty());
        assert_eq!(apply(&tools, None, "DONNÉES", |_| false).tools, [2]);
        assert_eq!(apply(&tools, None, "PING", |_| false).tools, [3]);
    }

    #[test]
    fn blank_search_is_ignored_but_text_is_not_trimmed() {
        let tools = sample();
        assert_eq!(apply(&tools, None, "   ", |_| false).tools.len(), 4);
        assert!(apply(&tools, None, " Zone", |_| false).tools.is_empty());
        assert_eq!(apply(&tools, None, "des ", |_| false).tools, [2]);
    }

    #[test]
    fn favorites_are_split_only_without_category() {
        let tools = sample();
        let favorite = |name: &str| name == "Zone" || name == "Éditeur";

        let all = apply(&tools, None, "", favorite);
        assert_eq!(all.favorites, [1, 0]);
        assert_eq!(all.tools, [2, 3]);

        let system = apply(&tools, Some(ToolCategory::Systeme), "", favorite);
        assert!(system.favorites.is_empty());
        assert_eq!(system.tools, [1, 0]);
    }

    #[test]
    fn equal_names_keep_their_order() {
        let tools = [
            tool("A", "1", ToolCategory::Systeme),
            tool("A", "2", ToolCategory::Systeme),
        ];
        assert_eq!(apply(&tools, None, "", |_| false).tools, [0, 1]);
    }
}
