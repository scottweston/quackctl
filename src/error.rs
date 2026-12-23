use thiserror::Error;

#[derive(Debug, Error)]
pub enum Error {
    #[error("{0}")]
    Message(String),

    #[error("HID error: {0}")]
    Hid(String),

    #[error("no matching Ducky OK-HE HID interface found")]
    DeviceNotFound,

    #[error("timed out waiting for a HID response to {category:#04x} {command:#04x}")]
    Timeout { category: u8, command: u8 },

    #[error("short HID response: got {got} bytes, need at least {need}")]
    ShortResponse { got: usize, need: usize },

    #[error("unexpected HID response: expected {expected_category:#04x} {expected_command:#04x}, got {got_category:#04x} {got_command:#04x}")]
    UnexpectedResponse {
        expected_category: u8,
        expected_command: u8,
        got_category: u8,
        got_command: u8,
    },

    #[error("device returned status {0:#04x}")]
    DeviceStatus(u8),

    #[error("invalid packet: {0}")]
    InvalidPacket(String),

    #[error("config error: {0}")]
    Config(String),

    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
}

impl Error {
    pub fn msg(msg: impl Into<String>) -> Self {
        Self::Message(msg.into())
    }
}

pub type Result<T> = std::result::Result<T, Error>;
