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

//! Informations réseau et système du poste.

use windows::Win32::NetworkManagement::IpHelper::{
    GAA_FLAG_INCLUDE_GATEWAYS, GetAdaptersAddresses, IF_TYPE_SOFTWARE_LOOPBACK, IF_TYPE_TUNNEL,
    IP_ADAPTER_ADDRESSES_LH,
};
use windows::Win32::NetworkManagement::Ndis::IfOperStatusUp;
use windows::Win32::NetworkManagement::NetManagement::{
    NETSETUP_JOIN_STATUS, NetApiBufferFree, NetGetJoinInformation, NetSetupDomainName,
};
use windows::Win32::Networking::WinSock::{AF_INET, SOCKADDR_IN, SOCKET_ADDRESS};
use windows::Win32::System::Registry::{
    HKEY_LOCAL_MACHINE, RRF_RT_REG_DWORD, RRF_RT_REG_SZ, RegGetValueW,
};
use windows::Win32::System::SystemInformation::{
    COMPUTER_NAME_FORMAT, ComputerNameDnsDomain, ComputerNameDnsHostname, GetComputerNameExW,
};
use windows::Win32::System::WindowsProgramming::GetUserNameW;
use windows::core::{PCWSTR, PWSTR, w};

/// Affiché quand une information est introuvable.
const UNKNOWN: &str = "—";

const VERSION_KEY: PCWSTR = w!(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion");

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SystemInfo {
    pub host_name: String,
    pub domain_or_workgroup: String,
    pub user_name: String,
    /// Deux lignes : « Windows 11 Pro 24H2 » puis « Build 26100.2033 ».
    pub os_version: String,
    /// Une adresse par ligne.
    pub ipv4_addresses: String,
    pub default_gateway: String,
    /// Séparés par « , ».
    pub dns_servers: String,
}

/// Bloquant : à appeler hors du thread d'interface.
pub fn snapshot() -> SystemInfo {
    let network = network_info();
    let host_name = computer_name(ComputerNameDnsHostname);

    SystemInfo {
        domain_or_workgroup: domain_or_workgroup()
            .or_else(|| host_name.clone())
            .unwrap_or_else(|| UNKNOWN.to_owned()),
        host_name: host_name.unwrap_or_else(|| UNKNOWN.to_owned()),
        user_name: user_name().unwrap_or_else(|| UNKNOWN.to_owned()),
        os_version: os_version(),
        ipv4_addresses: join_or_unknown(&network.addresses, "\n"),
        default_gateway: network.gateway.unwrap_or_else(|| UNKNOWN.to_owned()),
        dns_servers: join_or_unknown(&network.dns_servers, ", "),
    }
}

fn join_or_unknown(values: &[String], separator: &str) -> String {
    if values.is_empty() {
        UNKNOWN.to_owned()
    } else {
        values.join(separator)
    }
}

fn computer_name(format: COMPUTER_NAME_FORMAT) -> Option<String> {
    let mut length = 0u32;
    // SAFETY : sans tampon, l'appel ne fait qu'écrire la taille requise dans `length`.
    let _ = unsafe { GetComputerNameExW(format, None, &mut length) };
    if length == 0 {
        return None;
    }

    let mut buffer = vec![0u16; length as usize];
    // SAFETY : `buffer` contient bien `length` caractères.
    unsafe { GetComputerNameExW(format, Some(PWSTR(buffer.as_mut_ptr())), &mut length) }.ok()?;
    non_blank(String::from_utf16_lossy(buffer.get(..length as usize)?))
}

fn non_blank(value: String) -> Option<String> {
    (!value.trim().is_empty()).then_some(value)
}

/// Nom DNS du domaine si le poste y est joint, sinon nom du groupe de travail.
fn domain_or_workgroup() -> Option<String> {
    let mut name = PWSTR::null();
    let mut status = NETSETUP_JOIN_STATUS::default();
    // SAFETY : les deux pointeurs de sortie sont valides ; serveur nul = poste local.
    let error = unsafe { NetGetJoinInformation(PCWSTR::null(), &mut name, &mut status) };
    if error != 0 || name.is_null() {
        return None;
    }

    // SAFETY : en cas de succès, `name` est une chaîne terminée par un zéro.
    let netbios = String::from_utf16_lossy(unsafe { name.as_wide() });
    // SAFETY : tampon alloué par NetGetJoinInformation, libéré une seule fois.
    unsafe { NetApiBufferFree(Some(name.0.cast_const().cast())) };

    let dns_domain = if status == NetSetupDomainName {
        computer_name(ComputerNameDnsDomain)
    } else {
        None
    };
    dns_domain.or_else(|| non_blank(netbios))
}

fn user_name() -> Option<String> {
    // UNLEN (256) plus le zéro final.
    let mut buffer = [0u16; 257];
    let mut length = buffer.len() as u32;
    // SAFETY : `length` correspond à la taille réelle de `buffer`.
    unsafe { GetUserNameW(Some(PWSTR(buffer.as_mut_ptr())), &mut length) }.ok()?;
    // La longueur renvoyée inclut le zéro final.
    non_blank(String::from_utf16_lossy(
        buffer.get(..(length as usize).checked_sub(1)?)?,
    ))
}

fn registry_string(value: PCWSTR) -> Option<String> {
    let mut buffer = [0u16; 256];
    let mut size = size_of_val(&buffer) as u32;
    // SAFETY : `size` est la taille en octets de `buffer` ; le type est restreint à REG_SZ.
    let error = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            VERSION_KEY,
            value,
            RRF_RT_REG_SZ,
            None,
            Some(buffer.as_mut_ptr().cast()),
            Some(&mut size),
        )
    };
    if error.0 != 0 {
        return None;
    }

    let text = buffer.get(..size as usize / 2)?;
    let end = text.iter().position(|&c| c == 0).unwrap_or(text.len());
    Some(String::from_utf16_lossy(&text[..end]))
}

fn registry_number(value: PCWSTR) -> Option<u32> {
    let mut number = 0u32;
    let mut size = size_of::<u32>() as u32;
    // SAFETY : `number` fait `size` octets ; le type est restreint à REG_DWORD.
    let error = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            VERSION_KEY,
            value,
            RRF_RT_REG_DWORD,
            None,
            Some((&raw mut number).cast()),
            Some(&mut size),
        )
    };
    (error.0 == 0).then_some(number)
}

fn os_version() -> String {
    format_os_version(
        registry_string(w!("ProductName")).as_deref(),
        registry_string(w!("DisplayVersion")).as_deref(),
        registry_string(w!("CurrentBuildNumber")).as_deref(),
        registry_number(w!("UBR")),
    )
}

/// ProductName contient toujours « Windows 10 » sous Windows 11 : seul le numéro de build
/// (>= 22000) permet de corriger.
fn format_os_version(
    product_name: Option<&str>,
    display_version: Option<&str>,
    build_number: Option<&str>,
    ubr: Option<u32>,
) -> String {
    const WINDOWS_10: &str = "Windows 10";

    let mut product = product_name.unwrap_or("Windows").to_owned();
    let is_windows_11 = build_number
        .and_then(|b| b.trim().parse::<u32>().ok())
        .is_some_and(|b| b >= 22000);
    let starts_with_10 = product
        .get(..WINDOWS_10.len())
        .is_some_and(|p| p.eq_ignore_ascii_case(WINDOWS_10));
    if is_windows_11 && starts_with_10 {
        product.replace_range(..WINDOWS_10.len(), "Windows 11");
    }

    if let Some(version) = display_version.filter(|v| !v.is_empty()) {
        product = format!("{product} {version}");
    }

    match (build_number, ubr) {
        (Some(build), Some(ubr)) => format!("{product}\nBuild {build}.{ubr}"),
        (Some(build), None) => format!("{product}\nBuild {build}"),
        (None, _) => product,
    }
}

#[derive(Default)]
struct NetworkInfo {
    addresses: Vec<String>,
    gateway: Option<String>,
    dns_servers: Vec<String>,
}

/// Ajoute en conservant l'ordre et sans doublon.
fn push_unique(values: &mut Vec<String>, value: String) {
    if !values.contains(&value) {
        values.push(value);
    }
}

/// # Safety
/// `address.lpSockaddr` doit être nul ou désigner `iSockaddrLength` octets lisibles.
unsafe fn ipv4_of(address: &SOCKET_ADDRESS) -> Option<String> {
    if address.lpSockaddr.is_null() || (address.iSockaddrLength as usize) < size_of::<SOCKADDR_IN>()
    {
        return None;
    }
    // SAFETY : pointeur non nul et assez long ; la lecture non alignée est sûre.
    let socket = unsafe { address.lpSockaddr.cast::<SOCKADDR_IN>().read_unaligned() };
    if socket.sin_family != AF_INET {
        return None;
    }
    // SAFETY : toutes les variantes de l'union couvrent les mêmes 4 octets.
    let raw = unsafe { socket.sin_addr.S_un.S_addr };
    // Les octets sont déjà dans l'ordre réseau en mémoire.
    Some(std::net::Ipv4Addr::from(raw.to_ne_bytes()).to_string())
}

fn network_info() -> NetworkInfo {
    const ERROR_SUCCESS: u32 = 0;
    const ERROR_BUFFER_OVERFLOW: u32 = 111;

    let mut size = 16 * 1024u32;
    // La taille requise peut augmenter entre deux appels : on réessaie un nombre borné de fois.
    for _ in 0..5 {
        // Des u64 garantissent l'alignement de IP_ADAPTER_ADDRESSES_LH.
        let mut buffer = vec![0u64; (size as usize).div_ceil(size_of::<u64>())];
        let first = buffer.as_mut_ptr().cast::<IP_ADAPTER_ADDRESSES_LH>();
        // SAFETY : `buffer` est aligné et contient au moins `size` octets.
        let error = unsafe {
            GetAdaptersAddresses(
                u32::from(AF_INET.0),
                GAA_FLAG_INCLUDE_GATEWAYS,
                None,
                Some(first),
                &mut size,
            )
        };
        match error {
            // SAFETY : en cas de succès, la liste chaînée est entièrement dans `buffer`.
            ERROR_SUCCESS => return unsafe { read_adapters(first) },
            ERROR_BUFFER_OVERFLOW => {}
            _ => break,
        }
    }
    NetworkInfo::default()
}

/// # Safety
/// `first` doit être la liste remplie par GetAdaptersAddresses, encore allouée.
unsafe fn read_adapters(first: *const IP_ADAPTER_ADDRESSES_LH) -> NetworkInfo {
    let mut info = NetworkInfo::default();
    let mut adapter_pointer = first;

    // SAFETY : chaque maillon est nul ou valide tant que le tampon existe.
    while let Some(adapter) = unsafe { adapter_pointer.as_ref() } {
        adapter_pointer = adapter.Next;
        if adapter.OperStatus != IfOperStatusUp
            || adapter.IfType == IF_TYPE_SOFTWARE_LOOPBACK
            || adapter.IfType == IF_TYPE_TUNNEL
        {
            continue;
        }

        let mut unicast = adapter.FirstUnicastAddress;
        // SAFETY : même liste, même durée de vie.
        while let Some(entry) = unsafe { unicast.as_ref() } {
            // SAFETY : adresse fournie par l'API.
            if let Some(ip) = unsafe { ipv4_of(&entry.Address) } {
                push_unique(&mut info.addresses, ip);
            }
            unicast = entry.Next;
        }

        let mut gateway = adapter.FirstGatewayAddress;
        // SAFETY : même liste, même durée de vie.
        while let Some(entry) = unsafe { gateway.as_ref() } {
            if info.gateway.is_none() {
                // SAFETY : adresse fournie par l'API.
                info.gateway = unsafe { ipv4_of(&entry.Address) };
            }
            gateway = entry.Next;
        }

        let mut dns = adapter.FirstDnsServerAddress;
        // SAFETY : même liste, même durée de vie.
        while let Some(entry) = unsafe { dns.as_ref() } {
            // SAFETY : adresse fournie par l'API.
            if let Some(ip) = unsafe { ipv4_of(&entry.Address) } {
                push_unique(&mut info.dns_servers, ip);
            }
            dns = entry.Next;
        }
    }
    info
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_11_is_detected_from_the_build_number() {
        assert_eq!(
            format_os_version(
                Some("Windows 10 Pro"),
                Some("24H2"),
                Some("26100"),
                Some(2033)
            ),
            "Windows 11 Pro 24H2\nBuild 26100.2033"
        );
        assert_eq!(
            format_os_version(Some("Windows 10 Pro"), Some("22H2"), Some("19045"), None),
            "Windows 10 Pro 22H2\nBuild 19045"
        );
        assert_eq!(
            format_os_version(
                Some("Windows Server 2022"),
                Some(""),
                Some("20348"),
                Some(1)
            ),
            "Windows Server 2022\nBuild 20348.1"
        );
        assert_eq!(format_os_version(None, None, None, Some(1)), "Windows");
    }

    #[test]
    fn lists_are_deduplicated_in_order() {
        let mut values = Vec::new();
        for value in ["b", "a", "b"] {
            push_unique(&mut values, value.to_owned());
        }
        assert_eq!(join_or_unknown(&values, ", "), "b, a");
        assert_eq!(join_or_unknown(&[], ", "), UNKNOWN);
    }

    #[test]
    fn snapshot_is_filled() {
        let info = snapshot();
        for value in [&info.host_name, &info.domain_or_workgroup, &info.user_name] {
            assert!(!value.is_empty() && value != UNKNOWN);
        }
        assert!(info.os_version.contains("\nBuild "));
        assert!(!info.ipv4_addresses.is_empty());
        assert!(!info.default_gateway.is_empty());
        assert!(!info.dns_servers.is_empty());
    }

    /// Affiche l'état réel du poste pour une comparaison manuelle avec PowerShell.
    #[test]
    #[ignore = "vérification manuelle"]
    fn print_snapshot() {
        println!("{:#?}", snapshot());
    }
}
