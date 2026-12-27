//! 本机 LAN IPv4 枚举（对齐 Go `internal/mobile/helpers.go` 的 `LanIP`）：
//! `GetAdaptersAddresses` 遍历已启用且非回环的网卡单播地址，交给 `xyz_core::mobile::pick_lan_ip` 挑选。

use xyz_core::mobile::pick_lan_ip;

#[cfg(windows)]
pub fn lan_ip() -> String {
    let addresses = windows_ipv4_addresses();
    pick_lan_ip(&addresses)
}

#[cfg(not(windows))]
pub fn lan_ip() -> String {
    String::new()
}

/// 列出全部非回环、非链路本地的 IPv4 访问地址（对齐 Go `main.go` 的 `lanAddresses`），
/// 供 `--web` banner 打印「局域网访问」提示。
#[cfg(windows)]
pub fn lan_addresses(port: u16) -> Vec<String> {
    windows_ipv4_addresses()
        .into_iter()
        .map(|ip| format!("http://{ip}:{port}"))
        .collect()
}

#[cfg(not(windows))]
pub fn lan_addresses(_port: u16) -> Vec<String> {
    Vec::new()
}

#[cfg(windows)]
fn windows_ipv4_addresses() -> Vec<String> {
    use std::net::Ipv4Addr;

    use windows::Win32::NetworkManagement::IpHelper::{
        GetAdaptersAddresses, GAA_FLAG_SKIP_ANYCAST, GAA_FLAG_SKIP_DNS_SERVER,
        GAA_FLAG_SKIP_MULTICAST, IF_TYPE_SOFTWARE_LOOPBACK, IP_ADAPTER_ADDRESSES_LH,
    };
    use windows::Win32::NetworkManagement::Ndis::IfOperStatusUp;
    use windows::Win32::Networking::WinSock::{AF_INET, SOCKADDR_IN};

    let mut out: Vec<String> = Vec::new();
    let flags = GAA_FLAG_SKIP_ANYCAST | GAA_FLAG_SKIP_MULTICAST | GAA_FLAG_SKIP_DNS_SERVER;
    let mut size: u32 = 16 * 1024;
    let mut buffer: Vec<u8> = Vec::new();
    for _ in 0..4 {
        buffer.resize(size as usize, 0);
        let ret = unsafe {
            GetAdaptersAddresses(
                AF_INET.0 as u32,
                flags,
                None,
                Some(buffer.as_mut_ptr() as *mut IP_ADAPTER_ADDRESSES_LH),
                &mut size,
            )
        };
        if ret == 0 {
            break;
        }
        // ERROR_BUFFER_OVERFLOW (111)：size 已更新为所需大小，重试
        if ret != 111 {
            return out;
        }
    }
    if buffer.len() < std::mem::size_of::<IP_ADAPTER_ADDRESSES_LH>() {
        return out;
    }
    let mut adapter = buffer.as_ptr() as *const IP_ADAPTER_ADDRESSES_LH;
    while !adapter.is_null() {
        let info = unsafe { &*adapter };
        let is_up = info.OperStatus == IfOperStatusUp;
        let is_loopback = info.IfType == IF_TYPE_SOFTWARE_LOOPBACK;
        if is_up && !is_loopback {
            let mut unicast = info.FirstUnicastAddress;
            while !unicast.is_null() {
                let entry = unsafe { &*unicast };
                let sockaddr = entry.Address.lpSockaddr;
                if !sockaddr.is_null() {
                    let family = unsafe { (*sockaddr).sa_family };
                    if family == AF_INET {
                        let sin = unsafe { &*(sockaddr as *const SOCKADDR_IN) };
                        let raw = unsafe { sin.sin_addr.S_un.S_addr };
                        let ip = Ipv4Addr::from(raw.to_ne_bytes());
                        if !ip.is_loopback() && !ip.is_link_local() {
                            out.push(ip.to_string());
                        }
                    }
                }
                unicast = entry.Next;
            }
        }
        adapter = info.Next;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lan_ip_is_empty_or_ipv4() {
        let ip = lan_ip();
        if !ip.is_empty() {
            assert!(ip.parse::<std::net::Ipv4Addr>().is_ok(), "{ip}");
        }
    }

    #[test]
    fn lan_addresses_are_local_ipv4_urls() {
        for address in lan_addresses(9123) {
            let rest = address
                .strip_prefix("http://")
                .unwrap_or_else(|| panic!("unexpected scheme: {address}"));
            let (host, port) = rest.rsplit_once(':').expect("host:port");
            assert_eq!(port, "9123");
            let ip: std::net::Ipv4Addr = host.parse().expect("ipv4 host");
            assert!(!ip.is_loopback() && !ip.is_link_local(), "{address}");
        }
    }
}
