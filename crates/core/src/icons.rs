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

//! Extraction des icônes natives.
//!
//! On essaie d'abord `ExtractIconExW`, qui lit la ressource icône embarquée dans le module
//! (fiable pour .exe/.dll/.cpl) ; pour les fichiers sans ressource icône propre (consoles MMC
//! .msc), on se rabat sur `SHGetFileInfoW`, qui suit le même pipeline shell que l'Explorateur.

use crate::availability::{file_exists, resolve_icon_source};
use crate::models::ToolItem;
use std::fs::File;
use std::io::{BufRead, BufReader, Seek};
use std::path::Path;
use std::sync::{Mutex, PoisonError};
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAP, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, DIB_RGB_COLORS, DeleteDC,
    DeleteObject, GetDIBits, GetObjectW, HBITMAP, HDC,
};
use windows::Win32::Storage::FileSystem::{FILE_ATTRIBUTE_NORMAL, FILE_FLAGS_AND_ATTRIBUTES};
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize};
use windows::Win32::UI::Shell::{
    ExtractIconExW, SHFILEINFOW, SHGFI_FLAGS, SHGFI_ICON, SHGFI_LARGEICON, SHGFI_USEFILEATTRIBUTES,
    SHGetFileInfoW,
};
use windows::Win32::UI::WindowsAndMessaging::{DestroyIcon, GetIconInfo, HICON, ICONINFO};
use windows::core::{HSTRING, PCWSTR};

/// `SHGetFileInfoW` n'est pas sûr en appels concurrents (échecs intermittents observés) : on les
/// sérialise.
static SHELL_LOCK: Mutex<()> = Mutex::new(());

/// Image RGBA 8 bits, alpha non prémultiplié, lignes de haut en bas.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IconImage {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// Icône de l'outil, ou icône générique de document à défaut. À appeler depuis un thread ayant
/// initialisé COM en STA (voir `with_sta`).
pub fn icon_for_tool(tool: &ToolItem) -> Option<IconImage> {
    // Une image fournie par le catalogue est prioritaire : aucune extraction dans ce cas.
    let icon = match &tool.icon_image_path {
        Some(path) => load_png(Path::new(path)),
        None => resolve_icon_source(tool).and_then(|path| extract_icon(&path)),
    };
    // Même repli que l'Explorateur pour un type de fichier inconnu (outils absents du poste).
    icon.or_else(generic_icon)
}

/// Exécute `f` avec COM initialisé en STA sur le thread courant, puis le libère.
pub fn with_sta<R>(f: impl FnOnce() -> R) -> R {
    /// Libère COM à la sortie de portée, y compris en cas de panique.
    struct Apartment;
    impl Drop for Apartment {
        fn drop(&mut self) {
            // SAFETY: créé seulement après un `CoInitializeEx` réussi sur ce même thread.
            unsafe { CoUninitialize() };
        }
    }

    // SAFETY: aucun paramètre réservé ; la libération est assurée par `Apartment`.
    let result = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    // `then` (et non `then_some`) : en cas d'échec, `Apartment` ne doit pas même être construit.
    let _apartment = result.is_ok().then(|| Apartment);
    f()
}

fn load_png(path: &Path) -> Option<IconImage> {
    if !file_exists(path) {
        return None;
    }
    decode_png(BufReader::new(File::open(path).ok()?))
}

fn decode_png(source: impl BufRead + Seek) -> Option<IconImage> {
    let mut decoder = png::Decoder::new(source);
    // Palette, transparence et profondeurs diverses ramenées à 8 bits par canal.
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = decoder.read_info().ok()?;
    let mut buffer = vec![0; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut buffer).ok()?;
    let pixels = &buffer[..info.buffer_size()];

    let rgba = match info.color_type {
        png::ColorType::Rgba => pixels.to_vec(),
        png::ColorType::Rgb => pixels
            .as_chunks::<3>()
            .0
            .iter()
            .flat_map(|p| [p[0], p[1], p[2], 255])
            .collect(),
        png::ColorType::GrayscaleAlpha => pixels
            .as_chunks::<2>()
            .0
            .iter()
            .flat_map(|p| [p[0], p[0], p[0], p[1]])
            .collect(),
        png::ColorType::Grayscale => pixels.iter().flat_map(|&g| [g, g, g, 255]).collect(),
        png::ColorType::Indexed => return None,
    };

    Some(IconImage {
        width: info.width,
        height: info.height,
        rgba,
    })
}

/// Icône possédée, détruite à la sortie de portée.
struct OwnedIcon(HICON);

impl Drop for OwnedIcon {
    fn drop(&mut self) {
        // SAFETY: icône dont nous sommes propriétaires, détruite une seule fois.
        let _ = unsafe { DestroyIcon(self.0) };
    }
}

struct OwnedBitmap(HBITMAP);

impl Drop for OwnedBitmap {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            // SAFETY: bitmap dont nous sommes propriétaires, sélectionnée dans aucun DC.
            let _ = unsafe { DeleteObject(self.0.into()) };
        }
    }
}

struct MemoryDc(HDC);

impl Drop for MemoryDc {
    fn drop(&mut self) {
        // SAFETY: DC créé par `CreateCompatibleDC`, supprimé une seule fois.
        let _ = unsafe { DeleteDC(self.0) };
    }
}

fn extract_icon(path: &Path) -> Option<IconImage> {
    let wide = HSTRING::from(path.as_os_str());
    let icon = extract_from_module(&wide).or_else(|| {
        shell_icon(
            &wide,
            FILE_FLAGS_AND_ATTRIBUTES(0),
            SHGFI_ICON | SHGFI_LARGEICON,
        )
    })?;
    icon_to_image(&icon)
}

fn generic_icon() -> Option<IconImage> {
    let icon = shell_icon(
        &HSTRING::from("__admintoolbox_missing__"),
        FILE_ATTRIBUTE_NORMAL,
        SHGFI_ICON | SHGFI_LARGEICON | SHGFI_USEFILEATTRIBUTES,
    )?;
    icon_to_image(&icon)
}

fn extract_from_module(path: &HSTRING) -> Option<OwnedIcon> {
    let mut large = HICON::default();
    // SAFETY: chaîne terminée par zéro ; `large` peut recevoir l'unique icône demandée.
    let count = unsafe { ExtractIconExW(PCWSTR(path.as_ptr()), 0, Some(&mut large), None, 1) };
    // Construit avant le test du compte : un handle reçu est toujours détruit.
    let icon = (!large.is_invalid()).then(|| OwnedIcon(large));
    icon.filter(|_| count > 0)
}

fn shell_icon(
    path: &HSTRING,
    attributes: FILE_FLAGS_AND_ATTRIBUTES,
    flags: SHGFI_FLAGS,
) -> Option<OwnedIcon> {
    let mut info = SHFILEINFOW::default();
    let _lock = SHELL_LOCK.lock().unwrap_or_else(PoisonError::into_inner);
    // SAFETY: chaîne terminée par zéro ; `info` est valide et sa taille est transmise.
    let result = unsafe {
        SHGetFileInfoW(
            PCWSTR(path.as_ptr()),
            attributes,
            Some(&mut info),
            size_of::<SHFILEINFOW>() as u32,
            flags,
        )
    };
    let handle = info.hIcon;
    let icon = (!handle.is_invalid()).then(|| OwnedIcon(handle));
    icon.filter(|_| result != 0)
}

fn icon_to_image(icon: &OwnedIcon) -> Option<IconImage> {
    let mut info = ICONINFO::default();
    // SAFETY: icône valide et structure de sortie valide.
    unsafe { GetIconInfo(icon.0, &mut info) }.ok()?;
    // `GetIconInfo` crée des copies des bitmaps, à supprimer par l'appelant.
    let color = OwnedBitmap(info.hbmColor);
    let mask = OwnedBitmap(info.hbmMask);

    // SAFETY: aucun DC de référence : DC mémoire compatible avec l'écran.
    let dc = unsafe { CreateCompatibleDC(None) };
    if dc.is_invalid() {
        return None;
    }
    let dc = MemoryDc(dc);

    if color.0.is_invalid() {
        // Icône monochrome : le masque contient le masque ET puis le masque OU exclusif.
        let (width, height) = bitmap_size(&mask)?;
        let mut pixels = bitmap_pixels(&dc, &mask, width, height)?;
        let colors = pixels.split_off(pixels.len() / 2);
        let rgba = to_rgba(colors, &pixels);
        Some(IconImage {
            width,
            height: height / 2,
            rgba,
        })
    } else {
        let (width, height) = bitmap_size(&color)?;
        let colors = bitmap_pixels(&dc, &color, width, height)?;
        let mask = bitmap_pixels(&dc, &mask, width, height)?;
        let rgba = to_rgba(colors, &mask);
        Some(IconImage {
            width,
            height,
            rgba,
        })
    }
}

/// Convertit des pixels BGRA en RGBA. Sans canal alpha (tout à zéro), celui-ci est reconstruit
/// depuis le masque : blanc = transparent.
fn to_rgba(mut pixels: Vec<u8>, mask: &[u8]) -> Vec<u8> {
    let has_alpha = pixels.as_chunks::<4>().0.iter().any(|p| p[3] != 0);
    for (pixel, mask) in pixels
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .zip(mask.as_chunks::<4>().0)
    {
        pixel.swap(0, 2);
        if !has_alpha {
            pixel[3] = if mask[0] == 0 { 255 } else { 0 };
        }
    }
    pixels
}

fn bitmap_size(bitmap: &OwnedBitmap) -> Option<(u32, u32)> {
    let mut description = BITMAP::default();
    // SAFETY: le tampon de sortie a exactement la taille annoncée.
    let written = unsafe {
        GetObjectW(
            bitmap.0.into(),
            size_of::<BITMAP>() as i32,
            Some((&raw mut description).cast()),
        )
    };
    let width = u32::try_from(description.bmWidth).ok()?;
    let height = u32::try_from(description.bmHeight).ok()?;
    (written != 0 && (1..=1024).contains(&width) && (1..=2048).contains(&height))
        .then_some((width, height))
}

/// Pixels BGRA 32 bits de haut en bas.
fn bitmap_pixels(dc: &MemoryDc, bitmap: &OwnedBitmap, width: u32, height: u32) -> Option<Vec<u8>> {
    let mut info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width as i32,
            // Hauteur négative : lignes de haut en bas.
            biHeight: -(height as i32),
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut pixels = vec![0u8; width as usize * height as usize * 4];
    // SAFETY: `pixels` contient `height` lignes de `width` pixels 32 bits, format décrit par
    // `info` ; en BI_RGB 32 bits, aucune table de couleurs n'est écrite.
    let lines = unsafe {
        GetDIBits(
            dc.0,
            bitmap.0,
            0,
            height,
            Some(pixels.as_mut_ptr().cast()),
            &mut info,
            DIB_RGB_COLORS,
        )
    };
    (lines == height as i32).then_some(pixels)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::ToolCategory;
    use std::io::Cursor;

    fn tool(file_name: &'static str) -> ToolItem {
        ToolItem::new("Test", "Test", ToolCategory::Systeme, file_name)
    }

    fn assert_visible(image: &IconImage) {
        assert!(image.width > 0 && image.height > 0);
        assert_eq!(image.rgba.len(), (image.width * image.height * 4) as usize);
        assert!(image.rgba.as_chunks::<4>().0.iter().any(|p| p[3] == 255));
    }

    #[test]
    fn icone_de_regedit() {
        with_sta(|| {
            let icon = icon_for_tool(&tool("regedit.exe"));
            assert_ne!(icon, generic_icon());
            assert!(icon.is_some());
            if let Some(icon) = icon {
                assert_visible(&icon);
            }
        });
    }

    #[test]
    fn icone_generique_pour_un_outil_absent() {
        with_sta(|| {
            let generic = generic_icon();
            assert!(generic.is_some());
            assert_eq!(icon_for_tool(&tool("__admintoolbox_absent__.exe")), generic);
            if let Some(generic) = generic {
                assert_visible(&generic);
            }
        });
    }

    #[test]
    fn repli_shell_pour_une_console_mmc() {
        with_sta(|| {
            let icon = icon_for_tool(&tool("services.msc"));
            assert!(icon.is_some());
            assert_ne!(icon, generic_icon());
        });
    }

    #[test]
    fn tout_le_catalogue_a_une_icone() {
        with_sta(|| {
            for tool in crate::catalog::all() {
                let icon = icon_for_tool(tool);
                assert!(icon.is_some(), "{}", tool.name);
                // Image fournie (logo de Paramètres Windows) : elle doit être décodée.
                if let Some(path) = &tool.icon_image_path {
                    assert!(load_png(Path::new(path)).is_some(), "{path}");
                }
            }
        });
    }

    #[test]
    fn alpha_reconstruit_depuis_le_masque() {
        let pixels = vec![1, 2, 3, 0, 4, 5, 6, 0];
        let mask = [0, 0, 0, 0, 255, 255, 255, 0];
        assert_eq!(to_rgba(pixels, &mask), [3, 2, 1, 255, 6, 5, 4, 0]);
        // Alpha présent : conservé tel quel.
        assert_eq!(to_rgba(vec![1, 2, 3, 7], &mask[4..]), [3, 2, 1, 7]);
    }

    fn encode(color: png::ColorType, palette: Option<&[u8]>, data: &[u8]) -> Vec<u8> {
        let mut bytes = Vec::new();
        let mut encoder = png::Encoder::new(&mut bytes, 1, 1);
        encoder.set_color(color);
        encoder.set_depth(png::BitDepth::Eight);
        if let Some(palette) = palette {
            encoder.set_palette(palette.to_vec());
        }
        let written = encoder
            .write_header()
            .and_then(|mut w| w.write_image_data(data));
        assert!(written.is_ok());
        bytes
    }

    #[test]
    fn png_palette_et_rgb_etendus_en_rgba() {
        let indexed = encode(png::ColorType::Indexed, Some(&[10, 20, 30]), &[0]);
        let rgb = encode(png::ColorType::Rgb, None, &[10, 20, 30]);
        for bytes in [indexed, rgb] {
            let image = decode_png(Cursor::new(bytes));
            assert_eq!(image.map(|i| i.rgba), Some(vec![10, 20, 30, 255]));
        }
        assert_eq!(decode_png(Cursor::new(b"pas un png".to_vec())), None);
    }

    #[test]
    fn com_libere_meme_en_cas_de_panique() {
        // Si la STA restait initialisée, l'initialisation en MTA échouerait ensuite.
        std::thread::spawn(|| {
            let panicked = std::panic::catch_unwind(|| with_sta(|| panic!("volontaire")));
            assert!(panicked.is_err());
            // SAFETY: initialisation puis libération sur ce thread de test.
            let result =
                unsafe { CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED) };
            assert!(result.is_ok());
            // SAFETY: appariée avec l'initialisation réussie ci-dessus.
            unsafe { CoUninitialize() };
        })
        .join()
        .unwrap();
    }
}
