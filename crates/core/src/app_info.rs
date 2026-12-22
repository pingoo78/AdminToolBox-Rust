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

//! Métadonnées de l'application.

use std::os::windows::fs::MetadataExt;

use windows::Win32::Foundation::{FILETIME, SYSTEMTIME};
use windows::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTimeEx};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Affiché si la date de l'exécutable est illisible.
const UNKNOWN: &str = "—";

/// Date de dernière écriture de l'exécutable, heure locale, format « jj/MM/aaaa HH:mm ».
pub fn build_date() -> String {
    std::env::current_exe()
        .and_then(std::fs::metadata)
        .ok()
        .and_then(|metadata| format_local(metadata.last_write_time()))
        .unwrap_or_else(|| UNKNOWN.to_owned())
}

/// Convertit un FILETIME (UTC) avec les règles d'heure d'été en vigueur à cette date.
fn format_local(file_time: u64) -> Option<String> {
    let file_time = FILETIME {
        dwLowDateTime: file_time as u32,
        dwHighDateTime: (file_time >> 32) as u32,
    };
    let mut utc = SYSTEMTIME::default();
    let mut local = SYSTEMTIME::default();
    // SAFETY : entrée et sortie sont des structures locales valides.
    unsafe { FileTimeToSystemTime(&file_time, &mut utc) }.ok()?;
    // SAFETY : fuseau nul = fuseau courant ; les deux structures sont valides.
    unsafe { SystemTimeToTzSpecificLocalTimeEx(None, &utc, &mut local) }.ok()?;
    Some(format_date(&local))
}

fn format_date(date: &SYSTEMTIME) -> String {
    format!(
        "{:02}/{:02}/{:04} {:02}:{:02}",
        date.wDay, date.wMonth, date.wYear, date.wHour, date.wMinute
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn date_is_padded() {
        let date = SYSTEMTIME {
            wYear: 2026,
            wMonth: 3,
            wDay: 5,
            wHour: 7,
            wMinute: 9,
            ..Default::default()
        };
        assert_eq!(format_date(&date), "05/03/2026 07:09");
    }

    #[test]
    fn build_date_has_the_expected_shape() {
        let date = build_date();
        assert_eq!(date.len(), "jj/MM/aaaa HH:mm".len(), "{date}");
        assert_eq!(date.matches('/').count(), 2);
    }
}
