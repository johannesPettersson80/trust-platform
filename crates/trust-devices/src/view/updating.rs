//! `Update truST` at a runtime that is older than this truST (specification 25 §5.12): a chip gets the
//! firmware of this truST by the form that installs it, and another Linux computer is updated over SSH.
//! And `Install truST` at a chip whose access token is lost (§5.10).

use trust_runtime_client::VersionAdvice;

use super::chips;
use super::runtimes::Place;
use super::status::RuntimeStatus;
use super::types::{Action, Confirm, Emphasis, HostEffect, Op};
use crate::address;
use crate::inputs::Facts;
use crate::panes::forms;
use crate::request::ChipInstall;
use crate::texts::computers as texts;
use crate::texts::forms::CANCEL;

/// The identity of the action.
pub(crate) const UPDATE: &str = "update";

/// The action for the runtime `name` with `status` at `place`, when `advice` is to update it and that
/// can be done from here. A container's truST comes with its image, and this computer's with VS Code.
pub(super) fn offered(
    advice: Option<&VersionAdvice>,
    status: Option<&RuntimeStatus>,
    place: Place<'_>,
    name: &str,
    endpoint: Option<&str>,
) -> Option<Action> {
    if !advice?.updates_runtime() {
        return None;
    }
    let status = status?;
    let platform = status.platform.as_deref()?.trim();
    let chip = chips::all()
        .iter()
        .find(|chip| chip.identity.name == platform);
    let (op, confirm) = match (chip, place.site) {
        (Some(chip), _) if chips::installable(chip) => {
            let identity = status.runtime_id.as_deref().unwrap_or_default();
            (
                forms::update_chip(platform, name, endpoint?, identity),
                None,
            )
        }
        (None, Some(site))
            if place.container.is_none() && platform.to_lowercase().starts_with("linux") =>
        {
            let op = Op::Host {
                effect: HostEffect::UpdateComputer {
                    ssh: address::for_ssh(site),
                },
            };
            // Every program on that computer stops for it, not only the one of this runtime.
            let confirm = Confirm {
                text: texts::update_question(place.computer),
                confirm: texts::UPDATE_TRUST.to_owned(),
                cancel: CANCEL.to_owned(),
            };
            (op, Some(confirm))
        }
        _ => return None,
    };
    Some(Action {
        id: UPDATE.to_owned(),
        label: texts::UPDATE_TRUST.to_owned(),
        enabled: true,
        reason: None,
        emphasis: Emphasis::Secondary,
        confirm,
        op,
    })
}

/// `Install truST` at the chip on this computer's USB that answers at `endpoint`, for whoever lost its access
/// token: the chip then forgets what it has stored.
pub(super) fn anew(endpoint: &str, facts: &Facts) -> Option<Action> {
    let endpoint = endpoint.trim();
    let port = endpoint.strip_prefix("serial://")?;
    let name = facts.chips.get(endpoint)?.as_deref()?;
    let mut installable = chips::all().iter().filter(|chip| chips::installable(chip));
    let chip = installable.find(|chip| chip.identity.name == name)?;
    Some(Action {
        id: "install_again".to_owned(),
        label: texts::INSTALL_TRUST.to_owned(),
        enabled: true,
        reason: None,
        emphasis: Emphasis::Secondary,
        confirm: None,
        op: forms::install_again(&ChipInstall {
            chip: chip.identity.name.clone(),
            port: Some(port.to_owned()),
            reset: true,
            ..ChipInstall::default()
        }),
    })
}
