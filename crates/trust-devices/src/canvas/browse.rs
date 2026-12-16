//! `browse_request` (specification 25 §5.8 and §5.15): the `comm.browse_symbols` request that a
//! browse pane of the canvas sends. An `EtherCAT` bus's pane names the bus's `io.toml` instance and
//! sends no target, since a bus's settings are no browse target; the pane of a `SubDevice` that a
//! search found names the bus of the project's files on its adapter, the bus that its `Add
//! channels` writes ([`Bus`]). The pane of an OPC UA or ADS client connection sends the settings
//! of its one connection that a browse reads ([`crate::browse::pane_target`]), every other pane the
//! target that it opened with, and each the name of the connection that the target names.

use serde::Deserialize;
use serde_json::{json, Map, Value};

use super::act::CanvasActRequest;
use super::plans::{Bus, NoBus, Source};
use super::views;
use crate::texts::browse as browse_texts;

/// The arguments of `browse_request`: the pane's protocol, the kind of tree that it lists, the
/// target that it opened with, and the connection whose node it came from.
#[derive(Debug, Deserialize)]
pub(super) struct BrowseArgs {
    protocol: String,
    kind: String,
    #[serde(default)]
    target: Map<String, Value>,
    #[serde(flatten)]
    source: Source,
}

/// `browse_request`: `{"request": …}`, the `comm.browse_symbols` request that the pane sends (its
/// `protocol` and `kind`, then its `target`, for a client connection only what a browse reads of
/// it, and the `connection_name` that the target names, or an `EtherCAT` bus's `instance_id`), or
/// `{"error": …}`, what the pane shows instead
/// ([`views::BrowseErrorView`]) when it has no bus to browse.
pub(super) fn browse_request(request: &CanvasActRequest, args: &BrowseArgs) -> Value {
    if args.protocol != "ethercat" {
        let mut browse = json!({ "protocol": args.protocol, "kind": args.kind });
        if !args.target.is_empty() {
            let target = crate::browse::pane_target(&args.protocol, &args.target)
                .unwrap_or_else(|| args.target.clone());
            browse["target"] = Value::Object(target);
        }
        if let Some(name) = args
            .target
            .get("name")
            .and_then(Value::as_str)
            .filter(|name| !name.is_empty())
        {
            browse["connection_name"] = json!(name);
        }
        return json!({ "request": browse });
    }
    let bus = match request.project() {
        Some(project) => Bus::of(project, &args.source, &args.target),
        None => Err(NoBus::Refused(browse_texts::NO_PROJECT.to_owned())),
    };
    match bus {
        Ok(bus) => json!({ "request": {
            "protocol": args.protocol,
            "kind": args.kind,
            "instance_id": bus.instance,
        } }),
        Err(NoBus::Refused(reason) | NoBus::Unreadable(reason)) => json!({
            "error": views::browse_error(&args.protocol, None, Some(&reason)),
        }),
    }
}
