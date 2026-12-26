use crate::error::{Error, Result};

/// WebHID / hidraw payload size used by the OK-HE configurator.
pub const REPORT_LEN: usize = 64;
/// The configurator always calls `sendReport(0, payload)`.
pub const REPORT_ID: u8 = 0;

/// A 64-byte vendor command or response. Multi-byte integers are little-endian
/// unless a field is documented otherwise.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Packet {
    pub data: [u8; REPORT_LEN],
    received: usize,
}

impl Packet {
    pub fn new() -> Self {
        Self {
            data: [0; REPORT_LEN],
            received: REPORT_LEN,
        }
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Self> {
        if bytes.len() < 2 {
            return Err(Error::ShortResponse {
                got: bytes.len(),
                need: 2,
            });
        }
        let mut data = [0u8; REPORT_LEN];
        let n = bytes.len().min(REPORT_LEN);
        data[..n].copy_from_slice(&bytes[..n]);
        Ok(Self { data, received: n })
    }

    pub fn require(&self, need: usize) -> Result<()> {
        if self.received < need {
            return Err(Error::ShortResponse {
                got: self.received,
                need,
            });
        }
        Ok(())
    }
    pub fn payload(&self) -> &[u8] {
        &self.data[..self.received]
    }

    pub fn encode(fields: &[u8]) -> Result<Self> {
        if fields.len() > REPORT_LEN {
            return Err(Error::InvalidPacket(format!(
                "payload is {} bytes, maximum is {REPORT_LEN}",
                fields.len()
            )));
        }
        let mut packet = Self::new();
        packet.data[..fields.len()].copy_from_slice(fields);
        Ok(packet)
    }

    pub fn category(&self) -> u8 {
        self.data[0]
    }

    pub fn command(&self) -> u8 {
        self.data[1]
    }

    pub fn as_bytes(&self) -> &[u8; REPORT_LEN] {
        &self.data
    }

    pub fn u16_le(&self, offset: usize) -> Result<u16> {
        if offset >= self.received.saturating_sub(1) {
            return Err(Error::InvalidPacket(format!(
                "u16 read past end at offset {offset}"
            )));
        }
        Ok(u16::from_le_bytes([
            self.data[offset],
            self.data[offset + 1],
        ]))
    }

    pub fn matches(&self, category: u8, command: u8) -> bool {
        self.category() == category && self.command() == command
    }
}

impl Default for Packet {
    fn default() -> Self {
        Self::new()
    }
}

pub fn push_u16_le(out: &mut Vec<u8>, value: u16) {
    out.extend_from_slice(&value.to_le_bytes());
}

pub fn mm_to_um(mm: f32) -> u16 {
    (mm * 1000.0).round().clamp(0.0, u16::MAX as f32) as u16
}

pub fn um_to_mm(um: u16) -> f32 {
    f32::from(um) / 1000.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encode_pads_to_64_bytes() {
        let packet = Packet::encode(&[0x01, 0x02, 0x03]).unwrap();
        assert_eq!(packet.data.len(), 64);
        assert_eq!(&packet.data[..3], &[0x01, 0x02, 0x03]);
        assert!(packet.data[3..].iter().all(|b| *b == 0));
    }

    #[test]
    fn encode_rejects_oversized_payload() {
        let fields = vec![0u8; 65];
        assert!(Packet::encode(&fields).is_err());
    }

    #[test]
    fn from_bytes_zero_pads_short_input_reports() {
        let packet = Packet::from_bytes(&[0x05, 0x01, 0x00]).unwrap();
        assert_eq!(packet.category(), 0x05);
        assert_eq!(packet.command(), 0x01);
        assert_eq!(packet.data[3], 0);
    }

    #[test]
    fn little_endian_helpers_round_trip() {
        let mut fields = vec![0x04, 0x01];
        push_u16_le(&mut fields, 0x1234);
        let packet = Packet::encode(&fields).unwrap();
        assert_eq!(packet.u16_le(2).unwrap(), 0x1234);
        assert_eq!(mm_to_um(1.5), 1500);
        assert!((um_to_mm(1500) - 1.5).abs() < f32::EPSILON);
    }
}
