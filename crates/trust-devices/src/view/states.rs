//! The one word of every state (specification 25 §5.5). A connection's word depends on whether
//! its runtime runs: a device of a stopped runtime is not connected, whatever its settings say,
//! and a connection that a running runtime does not use yet says exactly that.

use serde_json::Value;

use super::health::{draft_like, tone_of};
use super::types::{Pill, Tone};
use crate::texts::states as texts;
use crate::topology;

/// The port of a fieldbus that the runtime makes up (specification 11 §6.5).
pub(crate) const MADE_UP: &str = "mock";

/// The protocols by which others reach a runtime, or that it runs for itself.
const SERVICES: [&str; 11] = [
    "opcua",
    "ads_server",
    "web",
    "discovery",
    "mesh",
    "openot",
    "realtime",
    "realtime_t0",
    "runtime_cloud",
    "federation",
    "tcp_server",
];

/// The protocols whose signals are on the board that the runtime runs on, or in the runtime itself.
const BUILT_IN: [&str; 6] = ["simulated", "loopback", "gpio", "analog", "pwm", "counter"];

/// Whether the signals of `protocol` belong to the runtime itself, so that they stand on its card and
/// no line leads to them.
pub(crate) fn is_built_in(protocol: &str) -> bool {
    BUILT_IN.contains(&protocol)
}

/// Whether others reach the runtime by `protocol`, or the runtime runs it for itself.
pub(crate) fn is_service(protocol: &str) -> bool {
    SERVICES.contains(&protocol)
}

/// The protocols of the program's own connections, its socket blocks (specification 42 §2).
const SOCKETS: [&str; 3] = ["tcp", "tcp_server", "udp"];

/// Whether the program itself opens the connection, with a socket block.
pub(crate) fn is_socket(protocol: &str) -> bool {
    SOCKETS.contains(&protocol)
}

/// What a connection is drawn from.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Reported<'a> {
    pub(crate) protocol: &'a str,
    pub(crate) role: &'a str,
    /// The health word of its runtime's report.
    pub(crate) health: &'a str,
    /// Whether the runtime runs, when that is known.
    pub(crate) runs: Option<bool>,
    /// Whether the runtime itself says nothing here: it does not answer, only announces itself or asks
    /// for its token. What another runtime says of its devices proves nothing.
    pub(crate) silent: bool,
    /// Whether the runtime is the simulator.
    pub(crate) simulator: bool,
    /// Whether what is wrong with it is that the device cannot be reached or does not answer.
    pub(crate) lost: bool,
}

/// Whether the runtime of a connection leaves it out also while it runs.
pub(crate) fn left_out(reported: Reported<'_>) -> bool {
    reported.simulator && is_not_simulated(reported.protocol)
}

/// Whether the simulator leaves `protocol` out: it connects what the project connects, and it runs
/// none of the services by which others reach a runtime (specification 13). What the program itself
/// serves with a socket block is the program's.
pub(crate) fn is_not_simulated(protocol: &str) -> bool {
    protocol != "tcp_server" && is_service(protocol)
}

/// Whether a service with this state works for others, or does when its runtime runs: the rest is only
/// listed.
pub(crate) fn is_wanted(state: &Pill) -> bool {
    const OFF: [&str; 4] = [
        texts::TURNED_OFF,
        texts::SWITCHED_OFF,
        texts::NOT_SET_UP,
        texts::NOT_IN_BUILD,
    ];
    !OFF.contains(&state.word.as_str())
}

/// What the project's files say of a connection, whether or not its runtime answers.
const IN_THE_FILES: [&str; 4] = ["disabled", "not_configured", "not_in_build", "refused"];

/// The state of a connection.
pub(crate) fn connection(reported: Reported<'_>) -> Pill {
    let health = reported.health.trim().to_ascii_lowercase();
    let service = is_service(reported.protocol);
    let switched = service || is_built_in(reported.protocol);
    let quiet = |word: &str| Pill {
        word: word.to_owned(),
        tone: Tone::Neutral,
        live: false,
    };
    if reported.role == "draft" {
        return Pill {
            tone: Tone::Muted,
            ..quiet(texts::NOT_SET_UP)
        };
    }
    if reported.silent && !IN_THE_FILES.contains(&health.as_str()) {
        return quiet(texts::RUNTIME_NOT_REACHABLE);
    }
    match health.as_str() {
        // The user turns a device off, the program its own socket block.
        "disabled" if is_socket(reported.protocol) => quiet(texts::SWITCHED_OFF),
        "disabled" => quiet(texts::TURNED_OFF),
        "switched_off" => quiet(texts::SWITCHED_OFF),
        "closed" => quiet(texts::CLOSED),
        "not_configured" => quiet(texts::NOT_SET_UP),
        "not_in_build" => quiet(texts::NOT_IN_BUILD),
        "configured_policy" | "configured" | "stopped" | "pending" | "unknown" | ""
            if reported.runs != Some(true) || left_out(reported) =>
        {
            quiet(if switched {
                texts::OFF
            } else {
                texts::NOT_CONNECTED
            })
        }
        "configured_policy" | "configured" => quiet(match reported.protocol {
            "discovery" => texts::NOBODY_FOUND,
            "runtime_cloud" | "federation" => texts::RULES_SET,
            _ => texts::NOT_ACTIVE_YET,
        }),
        "idle" => quiet(texts::NOT_USED_YET),
        "connecting" if reported.protocol == "mesh" => quiet(texts::NOBODY_FOUND),
        "connecting" if service => quiet(texts::NO_CLIENT_YET),
        "connecting" => quiet(texts::CONNECTING),
        "connected" => Pill {
            word: if switched {
                texts::ON
            } else {
                texts::CONNECTED
            }
            .to_owned(),
            tone: Tone::Ok,
            live: !draft_like(reported.protocol, reported.role, &health),
        },
        "refused" => Pill {
            tone: Tone::Error,
            ..quiet(texts::CHECK_SETTINGS)
        },
        "degraded" => Pill {
            tone: Tone::Warning,
            ..quiet(if reported.lost {
                texts::NO_CONNECTION
            } else {
                texts::WARNING
            })
        },
        "error" => Pill {
            tone: Tone::Error,
            ..quiet(
                if reported.lost || loses_its_connection(reported.protocol) {
                    texts::NO_CONNECTION
                } else {
                    texts::FAULT
                },
            )
        },
        "runtime_unreachable" => quiet(texts::RUNTIME_NOT_REACHABLE),
        "auth_failed" => Pill {
            tone: Tone::Warning,
            ..quiet(texts::LOGIN_REQUIRED)
        },
        other => Pill {
            tone: tone_of(other),
            ..quiet(&crate::texts::graph::health_word(other))
        },
    }
}

/// Whether an error of `protocol` says that there is no connection. The error of a driver can also
/// be the answer of a device that is there.
fn loses_its_connection(protocol: &str) -> bool {
    topology::is_client(protocol) || protocol == "tcp"
}

/// Whether the program has nothing to read from or write to the device, so that nobody has asked it.
pub(crate) fn is_unused(reported: Reported<'_>) -> bool {
    connection(reported).word == texts::NOT_USED_YET
}

/// Whether a connection with these settings leads to no hardware: a fieldbus that the runtime makes up,
/// to try a program without one.
pub(crate) fn is_made_up(protocol: &str, params: Option<&Value>) -> bool {
    let adapter = params.and_then(|params| params.get("adapter")?.as_str());
    protocol == "ethercat" && adapter.is_some_and(|adapter| adapter.trim() == MADE_UP)
}

/// Whether a connection reaches a real device over a cable or a network.
pub(crate) fn is_real(protocol: &str, params: Option<&Value>) -> bool {
    !is_built_in(protocol) && !is_service(protocol) && !is_made_up(protocol, params)
}

/// Whether the signals of `protocol` are its own channels or messages, chosen in its settings.
pub(crate) fn has_channels(protocol: &str) -> bool {
    is_built_in(protocol) || protocol == "can"
}

/// Whether the running runtime has the connection's settings but does not use them yet.
pub(crate) fn waits_for_restart(reported: Reported<'_>) -> bool {
    connection(reported).word == texts::NOT_ACTIVE_YET
}
