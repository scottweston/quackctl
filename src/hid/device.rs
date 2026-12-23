use super::transport::HidTransport;
use crate::error::{Error, Result};
use crate::protocol::{Packet, REPORT_ID, REPORT_LEN};
use hidapi::{HidApi, HidDevice};
use std::ffi::CString;
use std::time::Duration;

/// Vendor IDs present in the OK-HE configurator filter list.
pub const KNOWN_VIDS: &[u16] = &[0x1CA6, 0x38A6, 0x1A86, 0x391D, 0x371C, 0x3806, 0x31E3];
pub const USAGE_PAGE_FFB0: u16 = 0xFFB0;
pub const USAGE_PAGE_FF80: u16 = 0xFF80;
pub const CONFIG_USAGE: u16 = 0x0001;

#[derive(Clone, Debug)]
pub struct DeviceCandidate {
    pub path: String,
    pub vendor_id: u16,
    pub product_id: u16,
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

pub fn list_candidates() -> Result<Vec<DeviceCandidate>> {
    let api = HidApi::new().map_err(|e| Error::Hid(e.to_string()))?;
    let mut out = Vec::new();
    for info in api.device_list() {
        let vid = info.vendor_id();
        let pid = info.product_id();
        let usage_page = info.usage_page();
        let usage = info.usage();
        let vid_ok = KNOWN_VIDS.contains(&vid);
        let page_ok = usage_page == USAGE_PAGE_FFB0 || usage_page == USAGE_PAGE_FF80;
        if !(vid_ok && (page_ok || usage_page == 0)) {
            continue;
        }
        if page_ok && usage != 0 && usage != CONFIG_USAGE {
            continue;
        }
        out.push(DeviceCandidate {
            path: info.path().to_string_lossy().into_owned(),
            vendor_id: vid,
            product_id: pid,
            usage_page,
            usage,
            product: info.product_string().unwrap_or("").to_string(),
            serial: info.serial_number().unwrap_or("").to_string(),
        });
    }
    out.sort_by(|a, b| {
        let score = |c: &DeviceCandidate| {
            let page = if c.usage_page == USAGE_PAGE_FFB0 {
                0
            } else if c.usage_page == USAGE_PAGE_FF80 {
                1
            } else {
                2
            };
            (page, c.vendor_id, c.product_id)
        };
        score(a).cmp(&score(b))
    });
    Ok(out)
}

pub fn open_first() -> Result<(HidapiTransport, DeviceCandidate)> {
    let candidates = list_candidates()?;
    let candidate = candidates.into_iter().next().ok_or(Error::DeviceNotFound)?;
    let transport = HidapiTransport::open_path(&candidate.path)?;
    Ok((transport, candidate))
}
