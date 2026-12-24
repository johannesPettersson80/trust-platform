//! A USB controller serves one connection at a time (specification 25 §5.2).
//! Reserve it before opening the OS handle. Opening a second handle can discard
//! an in-flight reply even on systems that allow the second open.

use std::collections::BTreeSet;
use std::io;
use std::sync::{Condvar, Mutex, PoisonError};
use std::time::Duration;

static ACTIVE: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());
static RELEASED: Condvar = Condvar::new();

#[derive(Debug)]
pub(super) struct Access(String);

impl Access {
    pub(super) fn acquire(name: &str, wait: Duration) -> io::Result<Self> {
        let key = one_name(name);
        let active = ACTIVE.lock().unwrap_or_else(PoisonError::into_inner);
        let (mut active, _) = RELEASED
            .wait_timeout_while(active, wait, |ports| ports.contains(&key))
            .unwrap_or_else(PoisonError::into_inner);
        if !active.insert(key.clone()) {
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                format!(
                    "serial port {name} is still in use after {} ms",
                    wait.as_millis()
                ),
            ));
        }
        Ok(Self(key))
    }
}

/// The one name of the serial port `name`, which has several, such as `/dev/ttyACM0` and its links
/// under `/dev/serial/by-id/`; Windows does not tell capital letters from small ones.
pub(super) fn one_name(name: &str) -> String {
    #[cfg(windows)]
    {
        name.to_ascii_uppercase()
    }
    #[cfg(not(windows))]
    {
        std::fs::canonicalize(name)
            .ok()
            .and_then(|path| path.into_os_string().into_string().ok())
            .unwrap_or_else(|| name.to_owned())
    }
}

impl Drop for Access {
    fn drop(&mut self) {
        ACTIVE
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&self.0);
        RELEASED.notify_all();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ControlClient, ControlEndpoint};

    #[test]
    fn a_second_client_waits_only_for_its_own_serial_line() {
        // A global lock also stalls a different PLC. No lock permits the
        // second handle to flush the first client's unread response.
        let name = "serial-access-first";
        let first = Access::acquire(name, Duration::ZERO).unwrap();
        let _other = Access::acquire("serial-access-other", Duration::ZERO).unwrap();
        let busy = Access::acquire(name, Duration::from_millis(5)).unwrap_err();
        assert_eq!(busy.kind(), io::ErrorKind::TimedOut);
        let next = std::thread::spawn(move || Access::acquire(name, Duration::from_secs(2)));
        drop(first);
        next.join().unwrap().unwrap();
    }

    #[test]
    fn a_failed_open_releases_the_port_and_a_busy_port_is_never_opened() {
        let name = "serial-access-missing-device";
        let endpoint = ControlEndpoint::Serial(name.to_owned());
        let connect = || ControlClient::connect(&endpoint, None, Duration::from_millis(5));
        let held = Access::acquire(name, Duration::ZERO).unwrap();
        assert!(connect().unwrap_err().to_string().contains("still in use"));
        drop(held);
        assert!(connect()
            .unwrap_err()
            .to_string()
            .contains("cannot open the serial port"));
        Access::acquire(name, Duration::ZERO).unwrap();
    }
}
