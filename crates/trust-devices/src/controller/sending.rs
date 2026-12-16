//! One control request to a runtime at a time (specification 25 §5.1 and §6.1): the bar and
//! Devices & Connections take the right to send before they read the runtime's state again, and
//! give it back once the answer came or did not. A second request to the same runtime waits for
//! nothing and is refused, so a double click never sends twice.

use std::sync::{Mutex, PoisonError};

/// The control endpoints that a request is being sent to.
static SENDING: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// The right to send one control request to the runtime at an endpoint. Dropping it gives the
/// right back.
#[derive(Debug)]
pub struct Sending {
    endpoint: String,
}

impl Sending {
    /// Takes the right for `endpoint`, or `None` while another request to it runs.
    #[must_use]
    pub fn take(endpoint: &str) -> Option<Self> {
        let endpoint = endpoint.trim().to_owned();
        let mut sending = SENDING.lock().unwrap_or_else(PoisonError::into_inner);
        if sending.contains(&endpoint) {
            return None;
        }
        sending.push(endpoint.clone());
        Some(Self { endpoint })
    }
}

impl Drop for Sending {
    fn drop(&mut self) {
        SENDING
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .retain(|endpoint| *endpoint != self.endpoint);
    }
}

#[cfg(test)]
mod tests {
    use super::Sending;

    #[test]
    fn a_second_request_to_a_runtime_is_refused_until_the_first_ends() {
        // Specification 25 §6.1: one request to a runtime runs at a time, from the bar or from
        // Devices & Connections. Wrong behaviour: a second right to the same runtime while the
        // first is held (a double click would send twice), a right that is never given back (the
        // runtime could never be asked again), or one runtime's request holding up another's.
        let first = Sending::take("tcp://sending-test-a:5680");
        assert!(first.is_some());
        assert!(Sending::take("tcp://sending-test-a:5680").is_none());
        assert!(
            Sending::take(" tcp://sending-test-a:5680 ").is_none(),
            "the endpoint is compared as it is trimmed"
        );
        assert!(Sending::take("tcp://sending-test-b:5680").is_some());
        drop(first);
        assert!(Sending::take("tcp://sending-test-a:5680").is_some());
    }
}
