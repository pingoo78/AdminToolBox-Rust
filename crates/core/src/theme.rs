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

//! Couleurs d'accentuation du système.

use windows::UI::ViewManagement::{UIColorType, UISettings};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rgb(pub u8, pub u8, pub u8);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AccentColors {
    /// SystemAccentColor.
    pub base: Rgb,
    /// Texte accentué en thème clair (SystemAccentColorDark2).
    pub text_on_light: Rgb,
    /// Texte accentué en thème sombre (SystemAccentColorLight3).
    pub text_on_dark: Rgb,
}

const FALLBACK: AccentColors = AccentColors {
    base: Rgb(0x00, 0x78, 0xD4),
    text_on_light: Rgb(0x00, 0x3E, 0x92),
    text_on_dark: Rgb(0x99, 0xEB, 0xFF),
};

/// Bleu Windows par défaut si l'API échoue.
pub fn accent_colors() -> AccentColors {
    system_accent_colors().unwrap_or(FALLBACK)
}

fn system_accent_colors() -> windows::core::Result<AccentColors> {
    let settings = UISettings::new()?;
    let color = |kind| settings.GetColorValue(kind).map(|c| Rgb(c.R, c.G, c.B));
    Ok(AccentColors {
        base: color(UIColorType::Accent)?,
        text_on_light: color(UIColorType::AccentDark2)?,
        text_on_dark: color(UIColorType::AccentLight3)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn luminance(Rgb(r, g, b): Rgb) -> u32 {
        299 * u32::from(r) + 587 * u32::from(g) + 114 * u32::from(b)
    }

    #[test]
    fn system_colors_are_readable_and_ordered() {
        let colors = system_accent_colors().unwrap();
        assert!(luminance(colors.text_on_light) < luminance(colors.base));
        assert!(luminance(colors.base) < luminance(colors.text_on_dark));
        assert_eq!(accent_colors(), colors);
    }
}
