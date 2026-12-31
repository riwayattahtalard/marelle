//! Dev-OS fork: the network cards the player's server can wake this PC by
//! (`server/src/wake.ts`): the real ones, up, with an address at home.

/// `aa:bb:cc:dd:ee:ff`, eight at most.
pub fn macs() -> Vec<String> {
    let mut macs = read();
    macs.sort();
    macs.dedup();
    macs.truncate(8);
    macs
}

fn written(card: &[u8]) -> Option<String> {
    // nothing, or everybody: not a card
    if card.len() != 6 || card.iter().all(|b| *b == 0) || card.iter().all(|b| *b == 0xff) {
        return None;
    }
    let parts: Vec<String> = card.iter().map(|b| format!("{b:02x}")).collect();
    Some(parts.join(":"))
}

#[cfg(windows)]
fn read() -> Vec<String> {
    use windows_sys::Win32::Foundation::{ERROR_BUFFER_OVERFLOW, NO_ERROR};
    use windows_sys::Win32::NetworkManagement::IpHelper::{
        GAA_FLAG_INCLUDE_GATEWAYS, GetAdaptersAddresses, IF_TYPE_ETHERNET_CSMACD,
        IF_TYPE_IEEE80211, IP_ADAPTER_ADDRESSES_LH,
    };
    use windows_sys::Win32::NetworkManagement::Ndis::IfOperStatusUp;
    use windows_sys::Win32::Networking::WinSock::AF_INET;

    let mut size = 16 * 1024u32;
    for _ in 0..4 {
        // u64: the structures need its alignment
        let mut buffer = vec![0u64; (size as usize).div_ceil(8)];
        // SAFETY: the buffer is as long as `size` says
        let result = unsafe {
            GetAdaptersAddresses(
                AF_INET as u32,
                GAA_FLAG_INCLUDE_GATEWAYS,
                std::ptr::null(),
                buffer.as_mut_ptr().cast(),
                &mut size,
            )
        };
        match result {
            NO_ERROR => {
                let mut macs = Vec::new();
                let mut at: *const IP_ADAPTER_ADDRESSES_LH = buffer.as_ptr().cast();
                // SAFETY: a list inside `buffer`, ended by a null pointer
                while let Some(adapter) = unsafe { at.as_ref() } {
                    let real = matches!(adapter.IfType, IF_TYPE_ETHERNET_CSMACD | IF_TYPE_IEEE80211)
                            && adapter.OperStatus == IfOperStatusUp
                            // the cards of virtual machines lead nowhere
                            && !adapter.FirstGatewayAddress.is_null();
                    let length = (adapter.PhysicalAddressLength as usize).min(8);
                    if real && let Some(mac) = written(&adapter.PhysicalAddress[..length]) {
                        macs.push(mac);
                    }
                    at = adapter.Next;
                }
                return macs;
            }
            ERROR_BUFFER_OVERFLOW => {}
            error => {
                log::info!("[remote] the network cards can't be read: {error}");
                break;
            }
        }
    }
    Vec::new()
}

#[cfg(target_os = "linux")]
fn read() -> Vec<String> {
    std::fs::read_dir("/sys/class/net")
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        // only a real card has a device behind it
        .filter(|path| path.join("device").exists())
        .filter_map(|path| std::fs::read_to_string(path.join("address")).ok())
        .filter_map(|text| {
            let card: Option<Vec<u8>> = text
                .trim()
                .split(':')
                .map(|part| u8::from_str_radix(part, 16).ok())
                .collect();
            written(&card?)
        })
        .collect()
}

#[cfg(not(any(windows, target_os = "linux")))]
fn read() -> Vec<String> {
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_card_is_written_as_the_server_reads_it() {
        assert_eq!(
            written(&[2, 0, 0xab, 0, 0, 1]).as_deref(),
            Some("02:00:ab:00:00:01")
        );
        assert_eq!(written(&[0; 6]), None);
        assert_eq!(written(&[0xff; 6]), None);
        assert_eq!(written(&[1, 2]), None);
        // whatever this PC has, the list is one the server takes
        assert!(macs().len() <= 8 && macs().iter().all(|mac| mac.len() == 17));
    }
}
