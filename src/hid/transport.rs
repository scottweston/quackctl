use crate::error::{Error, Result};
use crate::protocol::{commands::*, Packet};
use std::time::Duration;

/// Abstract HID transport so tests and offline development can use a mock.
pub trait HidTransport: Send {
    fn write_report(&mut self, packet: &Packet) -> Result<()>;
    fn read_report(&mut self, timeout: Duration) -> Result<Option<Packet>>;

    fn transact(&mut self, request: &Packet, timeout: Duration) -> Result<Packet> {
        self.write_report(request)?;
        let deadline = std::time::Instant::now() + timeout;
        loop {
            let remaining = deadline.saturating_duration_since(std::time::Instant::now());
            if remaining.is_zero() {
                return Err(Error::Timeout {
                    category: request.category(),
                    command: request.command(),
                });
            }
            match self.read_report(remaining)? {
                Some(response) if response.matches(request.category(), request.command()) => {
                    // Only match selectors present in the corresponding read replies.
                    let end = match (request.category(), request.command()) {
                        (CAT_LIGHTING, LIGHT_READ | LIGHT_CUSTOM_READ)
                        | (CAT_LAYOUT, LAYOUT_GET_ROW)
                        | (CAT_PERFORMANCE, PERF_GET)
                        | (CAT_MACRO, MACRO_GET) => 4,
                        (CAT_MACRO, MACRO_GET_MODE) => 3,
                        _ => 2,
                    };
                    response.require(end)?;
                    if request.data[2..end] != response.data[2..end] {
                        continue;
                    }
                    return Ok(response);
                }
                Some(_) => continue,
                None => {
                    return Err(Error::Timeout {
                        category: request.category(),
                        command: request.command(),
                    });
                }
            }
        }
    }
}
