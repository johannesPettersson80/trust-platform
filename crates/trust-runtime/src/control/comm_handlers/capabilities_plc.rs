//! What `comm.capabilities` says of the S7 and the EtherNet/IP client (specification 11,
//! "Communication schema, capabilities, and Test"): the state of the PLCs that the running program
//! reaches, by the readings of their links.

use super::contract::{
    CommHealth, CommId, CommNextAction, CommNextActionKind, RuntimeCapabilityStatus,
};
use super::{action, action_for_health, capability};
use crate::runtime::{ClientLink, LinkState};

/// The state of the client `id`, whose links are named `<protocol>:<name>`. `links` are those of
/// the running program; `None` when it does not answer.
pub(super) fn plc_client_capability(
    id: CommId,
    protocol: &str,
    links: Option<&[ClientLink]>,
) -> RuntimeCapabilityStatus {
    let Some(links) = links else {
        return told(
            id,
            false,
            CommHealth::Degraded,
            "The program does not answer, so nobody knows the state of its PLCs.",
            action(CommNextActionKind::OpenRuntimePane, "Show the runtime"),
        );
    };
    let readings: Vec<_> = links
        .iter()
        .filter_map(|link| {
            let name = link
                .reading
                .name
                .strip_prefix(protocol)?
                .strip_prefix(':')?;
            Some((name, &link.reading))
        })
        .collect();
    if readings.is_empty() {
        return told(
            id,
            false,
            CommHealth::NotConfigured,
            "No PLC is set up.",
            action(CommNextActionKind::Setup, "Add a PLC"),
        );
    }
    let in_trouble = readings
        .iter()
        .find(|(_, reading)| reading.state == LinkState::Failed)
        .or_else(|| {
            readings
                .iter()
                .find(|(_, reading)| reading.state == LinkState::Degraded)
        });
    if let Some((name, reading)) = in_trouble {
        let health = if reading.state == LinkState::Failed {
            CommHealth::Error
        } else {
            CommHealth::Degraded
        };
        let reason = reading.error.as_deref().unwrap_or("not connected");
        let detail = format!("{name}: {reason}");
        return told(id, true, health, &detail, action_for_health(health, true));
    }
    let health = if readings
        .iter()
        .all(|(_, reading)| reading.state == LinkState::Connected)
    {
        CommHealth::Connected
    } else {
        CommHealth::ConfiguredPolicy
    };
    let detail = match health {
        CommHealth::Connected => "Every PLC is connected.",
        _ => "Not every PLC is connected yet.",
    };
    told(id, true, health, detail, action_for_health(health, true))
}

fn told(
    id: CommId,
    configured: bool,
    health: CommHealth,
    detail: &str,
    next: CommNextAction,
) -> RuntimeCapabilityStatus {
    let operational = matches!(health, CommHealth::Connected);
    capability(
        id,
        true,
        configured,
        operational,
        None,
        health,
        detail,
        next,
    )
}

#[cfg(test)]
mod tests {
    use smol_str::SmolStr;

    use super::*;
    use crate::runtime::LinkReading;

    fn link(name: &str, state: LinkState, error: Option<&str>) -> ClientLink {
        ClientLink::of_block(
            None,
            LinkReading {
                name: SmolStr::new(name),
                state,
                error: error.map(str::to_owned),
                response_ms: 0,
                detail: None,
            },
            None,
        )
    }

    /// Catches a client that is called connected while one of its PLCs is not, one that shows the
    /// trouble of another client's PLC, and one that hides which PLC is in trouble.
    #[test]
    fn a_client_is_as_good_as_its_worst_plc() {
        let press = |state, error| link("s7:press", state, error);
        let oven = link("s7:oven", LinkState::Connected, None);
        let motor = link("enip:motor", LinkState::Failed, Some("no route"));
        for (links, health, configured, detail) in [
            (
                Some(vec![motor.clone()]),
                CommHealth::NotConfigured,
                false,
                "No PLC is set up.",
            ),
            (
                Some(vec![
                    oven.clone(),
                    press(LinkState::Failed, Some("Cannot connect to 192.0.2.20:102")),
                    motor.clone(),
                ]),
                CommHealth::Error,
                true,
                "press: Cannot connect to 192.0.2.20:102",
            ),
            (
                Some(vec![
                    oven.clone(),
                    press(LinkState::Degraded, Some("DB1.DBD4")),
                ]),
                CommHealth::Degraded,
                true,
                "press: DB1.DBD4",
            ),
            (
                Some(vec![oven.clone(), press(LinkState::Connecting, None)]),
                CommHealth::ConfiguredPolicy,
                true,
                "Not every PLC is connected yet.",
            ),
            (
                Some(vec![oven, press(LinkState::Connected, None), motor]),
                CommHealth::Connected,
                true,
                "Every PLC is connected.",
            ),
            (
                None,
                CommHealth::Degraded,
                false,
                "The program does not answer, so nobody knows the state of its PLCs.",
            ),
        ] {
            let status = plc_client_capability(CommId::S7, "s7", links.as_deref());
            assert_eq!(status.detail, detail);
            assert_eq!(status.health, health, "{detail}");
            assert_eq!(status.configured, configured, "{detail}");
            assert_eq!(
                status.operational,
                health == CommHealth::Connected,
                "{detail}"
            );
        }
    }
}
