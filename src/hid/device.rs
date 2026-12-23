use super::transport::HidTransport;
use crate::error::{Error, Result};
use crate::protocol::{Packet, REPORT_ID, REPORT_LEN};
use hidapi::{HidApi, HidDevice};
use std::collections::BTreeMap;
use std::ffi::CString;
use std::fs;
use std::path::Path;
use std::time::Duration;

/// Vendor IDs present in the OK-HE configurator filter list, plus the
/// hardware-confirmed DuckyChannel ID used by a physical OK-HE-75.
pub const KNOWN_VIDS: &[u16] = &[
    0x1CA6, 0x38A6, 0x1A86, 0x391D, 0x371C, 0x3806, 0x31E3, 0x3233,
];
/// DuckyChannel International Co., Ltd.
pub const OK_HE_75_VID: u16 = 0x3233;
/// Hardware-confirmed product ID for the Ducky OK-HE-75.
pub const OK_HE_75_PID: u16 = 0x2603;
/// USB interface that enumerates as the vendor HID "Device" collection.
pub const OK_HE_75_INTERFACE: i32 = 2;
pub const USAGE_PAGE_FFB0: u16 = 0xFFB0;
pub const USAGE_PAGE_FF80: u16 = 0xFF80;
pub const VENDOR_USAGE_PAGE_MIN: u16 = 0xFF00;
pub const CONFIG_USAGE: u16 = 0x0001;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeviceCandidate {
    pub path: String,
    pub vendor_id: u16,
    pub product_id: u16,
    pub interface_number: i32,
    pub usage_page: u16,
    pub usage: u16,
    pub product: String,
    pub serial: String,
}

pub struct HidapiTransport {
    device: HidDevice,
}

impl HidapiTransport {
    pub fn open_path(path: &str) -> Result<Self> {
        let api = HidApi::new().map_err(|e| Error::Hid(e.to_string()))?;
        let cpath = CString::new(path).map_err(|e| Error::Hid(e.to_string()))?;
        let device = api
            .open_path(&cpath)
            .map_err(|e| Error::Hid(e.to_string()))?;
        Ok(Self { device })
    }
}

impl HidTransport for HidapiTransport {
    fn write_report(&mut self, packet: &Packet) -> Result<()> {
        // hidraw expects a leading report-ID byte. The configurator uses ID 0.
        let mut buf = [0u8; REPORT_LEN + 1];
        buf[0] = REPORT_ID;
        buf[1..].copy_from_slice(packet.as_bytes());
        self.device
            .write(&buf)
            .map_err(|e| Error::Hid(e.to_string()))?;
        Ok(())
    }

    fn read_report(&mut self, timeout: Duration) -> Result<Option<Packet>> {
        let mut buf = [0u8; REPORT_LEN + 1];
        let timeout_ms = timeout.as_millis().min(i32::MAX as u128) as i32;
        let n = self
            .device
            .read_timeout(&mut buf, timeout_ms)
            .map_err(|e| Error::Hid(e.to_string()))?;
        if n == 0 {
            return Ok(None);
        }
        // Some stacks include the report ID, others return the 64-byte payload.
        let payload = if n == REPORT_LEN + 1 && buf[0] == REPORT_ID {
            &buf[1..=REPORT_LEN]
        } else if n >= REPORT_LEN {
            &buf[..REPORT_LEN]
        } else {
            &buf[..n]
        };
        Ok(Some(Packet::from_bytes(payload)?))
    }
}

pub fn is_known_vid(vid: u16) -> bool {
    KNOWN_VIDS.contains(&vid)
}

pub fn is_ok_he_75(vid: u16, pid: u16) -> bool {
    vid == OK_HE_75_VID && pid == OK_HE_75_PID
}

pub fn is_vendor_usage_page(usage_page: u16) -> bool {
    usage_page >= VENDOR_USAGE_PAGE_MIN
}

fn usage_rank(usage_page: u16) -> u8 {
    if usage_page == USAGE_PAGE_FFB0 {
        0
    } else if usage_page == USAGE_PAGE_FF80 {
        1
    } else if is_vendor_usage_page(usage_page) {
        2
    } else if usage_page == 0 {
        3
    } else {
        4
    }
}

/// Parse a Linux USB interface sysfs name such as `1-11.1:1.2`.
pub fn parse_usb_interface_component(name: &str) -> Option<i32> {
    let (_, rest) = name.rsplit_once(':')?;
    let (_, iface) = rest.split_once('.')?;
    iface.parse().ok()
}

fn sysfs_interface_number(hidraw_path: &str) -> Option<i32> {
    let name = Path::new(hidraw_path).file_name()?.to_str()?;
    if !name.starts_with("hidraw") {
        return None;
    }
    let mut current = fs::canonicalize(format!("/sys/class/hidraw/{name}/device")).ok()?;
    loop {
        if let Some(component) = current.file_name().and_then(|s| s.to_str()) {
            if let Some(iface) = parse_usb_interface_component(component) {
                return Some(iface);
            }
        }
        if !current.pop() {
            break;
        }
    }
    None
}

fn resolve_interface_number(path: &str, reported: i32) -> i32 {
    if reported >= 0 {
        reported
    } else {
        sysfs_interface_number(path).unwrap_or(reported)
    }
}

/// True when this HID collection is the vendor interface `quackctl` should open.
pub fn is_config_interface(device: &DeviceCandidate) -> bool {
    if !is_known_vid(device.vendor_id) {
        return false;
    }

    // Physical OK-HE-75: dmesg shows the vendor collection on USB interface 2
    // (`hidraw` "USB HID ... Device"), even if the usage page is not 0xFFB0/0xFF80.
    if is_ok_he_75(device.vendor_id, device.product_id)
        && device.interface_number == OK_HE_75_INTERFACE
    {
        return true;
    }

    if is_vendor_usage_page(device.usage_page) {
        return device.usage == 0 || device.usage == CONFIG_USAGE;
    }

    // hidapi reports usage page 0 when the report descriptor cannot be parsed.
    if device.usage_page == 0 {
        if is_ok_he_75(device.vendor_id, device.product_id) && device.interface_number >= 0 {
            return device.interface_number == OK_HE_75_INTERFACE;
        }
        return true;
    }

    false
}

fn candidate_rank(device: &DeviceCandidate) -> (u8, u8, u16, u16, i32) {
    let iface = if is_ok_he_75(device.vendor_id, device.product_id)
        && device.interface_number == OK_HE_75_INTERFACE
    {
        0
    } else {
        1
    };
    (
        iface,
        usage_rank(device.usage_page),
        device.vendor_id,
        device.product_id,
        device.interface_number,
    )
}

fn merge_candidate(existing: &mut DeviceCandidate, incoming: DeviceCandidate) {
    if usage_rank(incoming.usage_page) < usage_rank(existing.usage_page) {
        existing.usage_page = incoming.usage_page;
        existing.usage = incoming.usage;
    }
    if existing.interface_number < 0 && incoming.interface_number >= 0 {
        existing.interface_number = incoming.interface_number;
    }
    if existing.product.is_empty() && !incoming.product.is_empty() {
        existing.product = incoming.product;
    }
    if existing.serial.is_empty() && !incoming.serial.is_empty() {
        existing.serial = incoming.serial;
    }
}

fn enumerate_hid_interfaces() -> Result<Vec<DeviceCandidate>> {
    let api = HidApi::new().map_err(|e| Error::Hid(e.to_string()))?;
    let mut by_path: BTreeMap<String, DeviceCandidate> = BTreeMap::new();
    for info in api.device_list() {
        let path = info.path().to_string_lossy().into_owned();
        let candidate = DeviceCandidate {
            path: path.clone(),
            vendor_id: info.vendor_id(),
            product_id: info.product_id(),
            interface_number: resolve_interface_number(&path, info.interface_number()),
            usage_page: info.usage_page(),
            usage: info.usage(),
            product: info.product_string().unwrap_or("").to_string(),
            serial: info.serial_number().unwrap_or("").to_string(),
        };
        by_path
            .entry(path)
            .and_modify(|existing| merge_candidate(existing, candidate.clone()))
            .or_insert(candidate);
    }
    Ok(by_path.into_values().collect())
}

/// Every HID interface whose vendor ID is in [`KNOWN_VIDS`].
pub fn list_known_vid_interfaces() -> Result<Vec<DeviceCandidate>> {
    let mut out: Vec<_> = enumerate_hid_interfaces()?
        .into_iter()
        .filter(|device| is_known_vid(device.vendor_id))
        .collect();
    out.sort_by_key(candidate_rank);
    Ok(out)
}

pub fn list_candidates() -> Result<Vec<DeviceCandidate>> {
    let mut out: Vec<_> = list_known_vid_interfaces()?
        .into_iter()
        .filter(is_config_interface)
        .collect();
    out.sort_by_key(candidate_rank);
    Ok(out)
}

pub fn open_first() -> Result<(HidapiTransport, DeviceCandidate)> {
    let candidates = list_candidates()?;
    let candidate = candidates.into_iter().next().ok_or(Error::DeviceNotFound)?;
    let transport = HidapiTransport::open_path(&candidate.path)?;
    Ok((transport, candidate))
}

/// Format one `devices` / `devices --all` row.
pub fn format_device_line(device: &DeviceCandidate, show_match: bool) -> String {
    let iface = if device.interface_number >= 0 {
        device.interface_number.to_string()
    } else {
        "?".to_string()
    };
    let mut line = format!(
        "{:04x}:{:04x}\tiface={iface}\tpage={:04x} usage={}\t{}\t{}",
        device.vendor_id,
        device.product_id,
        device.usage_page,
        device.usage,
        device.product,
        device.path
    );
    if show_match {
        line.push_str(if is_config_interface(device) {
            "\tmatch=yes"
        } else {
            "\tmatch=no"
        });
    }
    line
}

#[cfg(test)]
mod tests {
    use super::*;

    fn iface(
        vid: u16,
        pid: u16,
        interface_number: i32,
        usage_page: u16,
        usage: u16,
    ) -> DeviceCandidate {
        DeviceCandidate {
            path: format!("/dev/hidraw{interface_number}"),
            vendor_id: vid,
            product_id: pid,
            interface_number,
            usage_page,
            usage,
            product: "OK-HE-75".into(),
            serial: "test".into(),
        }
    }

    #[test]
    fn known_vids_include_hardware_ok_he_75() {
        assert!(KNOWN_VIDS.contains(&OK_HE_75_VID));
        assert!(is_known_vid(0x3233));
        assert!(is_ok_he_75(0x3233, 0x2603));
        assert!(!is_ok_he_75(0x3233, 0x0001));
        assert_eq!(0x3233_u16, 12851);
        assert_eq!(0x2603_u16, 9731);
    }

    #[test]
    fn ok_he_75_interface_2_matches_even_with_unexpected_usage_page() {
        assert!(is_config_interface(&iface(
            0x3233, 0x2603, 2, 0x0001, 0x0006
        )));
        assert!(is_config_interface(&iface(
            0x3233, 0x2603, 2, 0xFF00, 0x0001
        )));
        assert!(is_config_interface(&iface(
            0x3233, 0x2603, 2, 0x0000, 0x0000
        )));
        assert!(is_config_interface(&iface(
            0x3233, 0x2603, 2, 0xFF1C, 0x0092
        )));
    }

    #[test]
    fn ok_he_75_keyboard_interfaces_are_not_selected() {
        assert!(!is_config_interface(&iface(
            0x3233, 0x2603, 0, 0x0001, 0x0006
        )));
        assert!(!is_config_interface(&iface(
            0x3233, 0x2603, 1, 0x0001, 0x0006
        )));
        assert!(!is_config_interface(&iface(
            0x3233, 0x2603, 0, 0x0000, 0x0000
        )));
        assert!(!is_config_interface(&iface(
            0x3233, 0x2603, 1, 0x0000, 0x0000
        )));
    }

    #[test]
    fn vendor_usage_pages_at_or_above_ff00_match() {
        assert!(is_config_interface(&iface(
            0x1CA6, 0x0001, 2, 0xFFB0, 0x0001
        )));
        assert!(is_config_interface(&iface(
            0x1CA6, 0x0001, 2, 0xFF80, 0x0001
        )));
        assert!(is_config_interface(&iface(
            0x3233, 0x2603, 3, 0xFF00, 0x0001
        )));
        assert!(is_config_interface(&iface(
            0x31E3, 0x1320, 2, 0xFFEF, 0x0000
        )));
        assert!(!is_config_interface(&iface(
            0x1CA6, 0x0001, 2, 0xFFB0, 0x0002
        )));
    }

    #[test]
    fn unknown_vid_never_matches() {
        assert!(!is_config_interface(&iface(
            0x046D, 0xC52B, 2, 0xFFB0, 0x0001
        )));
        assert!(!is_config_interface(&iface(
            0x046D, 0xC52B, 2, 0x0000, 0x0000
        )));
    }

    #[test]
    fn parse_linux_usb_interface_sysfs_name() {
        assert_eq!(parse_usb_interface_component("1-11.1:1.2"), Some(2));
        assert_eq!(parse_usb_interface_component("1-11.1:1.0"), Some(0));
        assert_eq!(parse_usb_interface_component("hidraw5"), None);
    }

    #[test]
    fn format_all_line_includes_requested_fields() {
        let device = iface(0x3233, 0x2603, 2, 0xFF00, 0x0001);
        let line = format_device_line(&device, true);
        assert!(line.contains("3233:2603"));
        assert!(line.contains("iface=2"));
        assert!(line.contains("page=ff00"));
        assert!(line.contains("usage=1"));
        assert!(line.contains("OK-HE-75"));
        assert!(line.contains("/dev/hidraw2"));
        assert!(line.contains("match=yes"));
    }

    #[test]
    fn ranking_prefers_ok_he_75_interface_2() {
        let mut devices = [
            iface(0x3233, 0x2603, 0, 0x0000, 0x0000),
            iface(0x3233, 0x2603, 2, 0x0000, 0x0000),
            iface(0x1CA6, 0x0001, 2, 0xFFB0, 0x0001),
        ];
        devices.sort_by_key(candidate_rank);
        assert_eq!(devices[0].vendor_id, 0x3233);
        assert_eq!(devices[0].interface_number, 2);
    }
}
