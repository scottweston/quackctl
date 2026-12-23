pub mod config;
pub mod daemon;
pub mod error;
pub mod hid;
pub mod keyboard;
pub mod keycode;
pub mod layout;
pub mod protocol;
pub mod tui;

pub use error::{Error, Result};
pub use hid::{
    DeviceCandidate, HidTransport, MockTransport, KNOWN_VIDS, OK_HE_75_PID, OK_HE_75_VID,
};
pub use keyboard::Keyboard;

use crate::hid::open_first;

pub fn open_keyboard(mock: bool) -> Result<Keyboard<Box<dyn HidTransport>>> {
    if mock {
        return Ok(Keyboard::new(Box::new(MockTransport::new())));
    }
    let (transport, _) = open_first()?;
    Ok(Keyboard::new(Box::new(transport)))
}

impl HidTransport for Box<dyn HidTransport> {
    fn write_report(&mut self, packet: &protocol::Packet) -> Result<()> {
        (**self).write_report(packet)
    }

    fn read_report(&mut self, timeout: std::time::Duration) -> Result<Option<protocol::Packet>> {
        (**self).read_report(timeout)
    }
}
