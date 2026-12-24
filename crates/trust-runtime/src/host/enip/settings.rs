//! A connection's settings as the fleet topology shows them (specification 11 §6.8.1a): the keys of
//! its entry in `enip.toml` (specification 50 §5 item 2), with the values that the runtime uses where
//! the file gives none, so that a project and its running program can be compared.

use std::time::Duration;

use serde_json::{json, Value};

use super::config::{Access, EnipConnection, EnipPoint};

impl EnipConnection {
    /// The settings of this connection.
    #[must_use]
    pub fn settings(&self) -> Value {
        json!({
            "name": self.name,
            "host": self.host,
            "port": self.port,
            "slot": self.slot,
            "cycle_ms": ms(self.cycle),
            "timeout_ms": ms(self.timeout),
            "retry_ms": ms(self.retry),
            "points": self.points.iter().map(point).collect::<Vec<_>>(),
        })
    }
}

fn ms(time: Duration) -> u64 {
    u64::try_from(time.as_millis()).unwrap_or(u64::MAX)
}

fn point(point: &EnipPoint) -> Value {
    let mut settings = json!({
        "var": point.var,
        "tag": point.tag,
        "access": match point.access {
            Access::Read => "read",
            Access::Write => "write",
            Access::ReadWrite => "read_write",
        },
    });
    if let Some(ty) = point.ty {
        settings["type"] = json!(ty);
    }
    settings
}
