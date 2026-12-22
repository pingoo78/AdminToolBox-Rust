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

//! Recherche de la dernière release GitHub.

use std::ffi::c_void;
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use serde_json::Value;
use windows::Win32::Networking::WinHttp::{
    WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_FLAG_SECURE, WINHTTP_QUERY_FLAG_NUMBER,
    WINHTTP_QUERY_STATUS_CODE, WinHttpCloseHandle, WinHttpConnect, WinHttpOpen, WinHttpOpenRequest,
    WinHttpQueryHeaders, WinHttpReadData, WinHttpReceiveResponse, WinHttpSendRequest,
    WinHttpSetTimeouts,
};
use windows::core::{HSTRING, PCWSTR, w};

const HOST: PCWSTR = w!("api.github.com");
const PATH: PCWSTR = w!("/repos/pingoo78/AdminToolBox-Rust/releases/latest");
const HTTPS_PORT: u16 = 443;
/// Durée maximale de toute la vérification.
const TIMEOUT: Duration = Duration::from_secs(5);
const MAX_RESPONSE: usize = 1_000_000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateStatus {
    Available(String),
    UpToDate,
    Unknown,
}

/// Bloquant (5 s au plus) : à appeler hors du thread d'interface.
pub fn check(current_version: &str) -> UpdateStatus {
    let current = current_version.to_owned();
    let deadline = Instant::now() + TIMEOUT;
    let (sender, receiver) = mpsc::channel();

    // Les délais WinHTTP s'appliquent étape par étape : la borne globale est garantie en
    // attendant le résultat d'un thread séparé, abandonné s'il dépasse le délai.
    let spawned = thread::Builder::new()
        .name("update-check".to_owned())
        .spawn(move || {
            let status = match fetch(&current, deadline) {
                Some(body) => analyze(&body, &current),
                None => UpdateStatus::Unknown,
            };
            // Le destinataire a pu abandonner : rien à faire dans ce cas.
            let _ = sender.send(status);
        });

    if spawned.is_err() {
        return UpdateStatus::Unknown;
    }
    receiver
        .recv_timeout(TIMEOUT)
        .unwrap_or(UpdateStatus::Unknown)
}

/// Analyse la réponse de l'API. Un tag illisible vaut « à jour », comme la version .NET.
fn analyze(body: &[u8], current_version: &str) -> UpdateStatus {
    let body = body.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(body);
    let Ok(json) = serde_json::from_slice::<Value>(body) else {
        return UpdateStatus::Unknown;
    };
    let tag = match json.get("tag_name") {
        Some(Value::String(tag)) => tag,
        Some(Value::Null) => return UpdateStatus::UpToDate,
        _ => return UpdateStatus::Unknown,
    };

    let latest = tag.trim_start_matches(['v', 'V']);
    match (parse_version(latest), parse_version(current_version)) {
        (Some(new), Some(current)) if new > current => UpdateStatus::Available(latest.to_owned()),
        _ => UpdateStatus::UpToDate,
    }
}

/// Reproduit System.Version : 2 à 4 nombres positifs (Int32) ; un composant absent vaut -1,
/// donc « 1.2 » < « 1.2.0 ».
fn parse_version(text: &str) -> Option<[i32; 4]> {
    let mut version = [-1i32; 4];
    let mut count = 0;
    for part in text.split('.') {
        let number: i32 = part
            .trim_matches(|c| c == ' ' || ('\t'..='\r').contains(&c))
            .parse()
            .ok()?;
        if number < 0 {
            return None;
        }
        *version.get_mut(count)? = number;
        count += 1;
    }
    (count >= 2).then_some(version)
}

/// Handle WinHTTP fermé automatiquement.
struct Handle(*mut c_void);

impl Handle {
    fn new(raw: *mut c_void) -> Option<Self> {
        (!raw.is_null()).then(|| Self(raw))
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY : handle non nul, possédé par cette valeur et fermé une seule fois.
        let _ = unsafe { WinHttpCloseHandle(self.0) };
    }
}

/// Temps restant en millisecondes ; `None` une fois l'échéance passée (0 voudrait dire infini).
fn remaining_ms(deadline: Instant) -> Option<i32> {
    let remaining = deadline
        .saturating_duration_since(Instant::now())
        .as_millis();
    i32::try_from(remaining).ok().filter(|&ms| ms > 0)
}

/// Corps de la réponse en cas de succès HTTP, `None` pour toute erreur.
fn fetch(current_version: &str, deadline: Instant) -> Option<Vec<u8>> {
    let agent = HSTRING::from(format!("AdminToolBox/{current_version}"));
    // SAFETY : chaînes terminées par un zéro, valides pendant l'appel.
    let session = Handle::new(unsafe {
        WinHttpOpen(
            &agent,
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            PCWSTR::null(),
            PCWSTR::null(),
            0,
        )
    })?;
    let timeout = remaining_ms(deadline)?;
    // SAFETY : handle de session valide.
    unsafe { WinHttpSetTimeouts(session.0, timeout, timeout, timeout, timeout) }.ok()?;

    // SAFETY : handle de session valide et nom d'hôte constant.
    let connection = Handle::new(unsafe { WinHttpConnect(session.0, HOST, HTTPS_PORT, 0) })?;
    // SAFETY : handle de connexion valide ; la liste de types acceptés nulle est permise.
    let request = Handle::new(unsafe {
        WinHttpOpenRequest(
            connection.0,
            w!("GET"),
            PATH,
            PCWSTR::null(),
            PCWSTR::null(),
            std::ptr::null(),
            WINHTTP_FLAG_SECURE,
        )
    })?;

    let headers: Vec<u16> = "Accept: application/vnd.github+json"
        .encode_utf16()
        .collect();
    // SAFETY : handle de requête valide ; aucun corps envoyé.
    unsafe { WinHttpSendRequest(request.0, Some(&headers), None, 0, 0, 0) }.ok()?;
    // SAFETY : handle de requête valide ; paramètre réservé nul.
    unsafe { WinHttpReceiveResponse(request.0, std::ptr::null_mut()) }.ok()?;

    let mut status = 0u32;
    let mut status_size = size_of::<u32>() as u32;
    // SAFETY : `status` fait `status_size` octets ; index nul permis.
    unsafe {
        WinHttpQueryHeaders(
            request.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            PCWSTR::null(),
            Some((&raw mut status).cast()),
            &mut status_size,
            std::ptr::null_mut(),
        )
    }
    .ok()?;
    if !(200..300).contains(&status) {
        return None;
    }

    let mut body = Vec::new();
    let mut chunk = vec![0u8; 8192];
    loop {
        remaining_ms(deadline)?;
        let mut read = 0u32;
        // SAFETY : `chunk` contient la taille annoncée ; lecture synchrone.
        unsafe {
            WinHttpReadData(
                request.0,
                chunk.as_mut_ptr().cast(),
                chunk.len() as u32,
                &mut read,
            )
        }
        .ok()?;
        if read == 0 {
            return Some(body);
        }
        body.extend_from_slice(chunk.get(..read as usize)?);
        if body.len() > MAX_RESPONSE {
            return None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tag(value: &str) -> UpdateStatus {
        analyze(format!(r#"{{"tag_name":{value}}}"#).as_bytes(), "1.1.0")
    }

    #[test]
    fn newer_tag_is_available_without_its_prefix() {
        assert_eq!(tag(r#""v1.2.0""#), UpdateStatus::Available("1.2.0".into()));
        assert_eq!(tag(r#""V2.0""#), UpdateStatus::Available("2.0".into()));
        assert_eq!(
            tag(r#""1.1.0.0""#),
            UpdateStatus::Available("1.1.0.0".into())
        );
    }

    #[test]
    fn older_or_unreadable_tag_is_up_to_date() {
        for value in [
            r#""v1.1.0""#,
            r#""1.1""#,
            r#""1.0.9""#,
            r#""2""#,
            r#""2.0-beta""#,
            "null",
        ] {
            assert_eq!(tag(value), UpdateStatus::UpToDate, "{value}");
        }
    }

    #[test]
    fn unexpected_response_is_unknown() {
        for body in ["", "pas du json", "{}", "[]", r#"{"tag_name":3}"#] {
            assert_eq!(
                analyze(body.as_bytes(), "1.1.0"),
                UpdateStatus::Unknown,
                "{body}"
            );
        }
    }

    #[test]
    fn versions_follow_system_version() {
        assert!(parse_version("1.2") < parse_version("1.2.0"));
        assert!(parse_version("1.10.0") > parse_version("1.9.0"));
        assert_eq!(parse_version(" 1 . +2 "), Some([1, 2, -1, -1]));
        for invalid in ["", "1", "1.", "1.-2", "1.2.3.4.5", "1.2147483648", "a.b"] {
            assert_eq!(parse_version(invalid), None, "{invalid}");
        }
    }

    #[test]
    #[ignore = "nécessite le réseau"]
    fn network_check() {
        let start = Instant::now();
        let status = check("1.1.0");
        println!("{status:?} en {:?}", start.elapsed());
        assert!(start.elapsed() < TIMEOUT + Duration::from_secs(1));
    }
}
