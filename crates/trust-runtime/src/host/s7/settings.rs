//! A connection's settings as the fleet topology shows them (specification 11 §6.8.1a): the keys of
//! its entry in `s7.toml` (specification 51 §4), with the values that the runtime uses where the file
//! gives none, so that a project and its running program can be compared.

use serde_json::{json, Value};

use super::config::{Access, Route, S7Connection};

impl S7Connection {
    /// The settings of this connection.
    #[must_use]
    pub fn settings(&self) -> Value {
        let mut settings = json!({
            "name": self.name.as_str(),
            "host": self.host,
            "port": self.port,
            "pdu_size": self.pdu_size,
            "cycle_ms": self.cycle_ms,
            "timeout_ms": self.timeout_ms,
            "retry_ms": self.retry_ms,
            "points": self.points.iter().map(|point| json!({
                "var": point.var.as_str(),
                "address": point.address_text.as_str(),
                "type": point.ty.to_string(),
                "access": match point.access {
                    Access::Read => "read",
                    Access::Write => "write",
                },
            })).collect::<Vec<_>>(),
        });
        match self.route {
            Route::RackSlot { rack, slot, kind } => {
                settings["rack"] = json!(rack);
                settings["slot"] = json!(slot);
                settings["connection_type"] = json!(kind.name());
            }
            Route::Tsaps => {
                settings["local_tsap"] = json!(self.tsaps.local);
                settings["remote_tsap"] = json!(self.tsaps.remote);
            }
        }
        settings
    }
}
