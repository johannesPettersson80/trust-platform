//! Samples that a point's global has no value for (specification 11, "OPC UA client configuration,
//! trust, and one-shot operation integrity"). The samples that fit are tested over a compiled
//! program (`runtime/compiled/link_change/tests/points_by_type.rs`).

use std::collections::BTreeMap;

use trust_runtime_core::io_image::IoEnumBinding;
use trust_runtime_core::native::image::type_kind as kind;
use trust_runtime_core::native::memory::TypeShape;

use super::super::*;
use super::declared_value;
use crate::runtime::{BoundGlobal, Interrupted, NamedGlobals};
use crate::value::{EnumValue, Value};

fn text(text: &str) -> Value {
    Value::String(text.into())
}

/// Specification 11: a sample that the type has no value for is refused with the reason, and the
/// type's last value is taken. A `SINT` holds -128 to 127, a `USINT` and a `BYTE` 0 to 255, a `CHAR`
/// one character of a code up to 16#FF and a `WCHAR` one up to 16#FFFF: the smiley is U+1F600. A type
/// with a range, `BYTE (0..20)`, takes the values of its base type; the write of the global checks the
/// range. Catches a number that wraps, 300 as the `BYTE` 44, a text whose first character passes for
/// the whole, and a range that keeps the number as the node gave it, which its global refuses.
#[test]
fn a_sample_outside_the_type_is_refused_with_the_reason() {
    let long = "a".repeat(50);
    for (sample, kind, why) in [
        (Value::Int(128), kind::SINT, "128 is no value of SINT"),
        (Value::Int(-129), kind::SINT, "-129 is no value of SINT"),
        (Value::UInt(256), kind::USINT, "256 is no value of USINT"),
        (Value::UInt(300), kind::BYTE, "300 is no value of BYTE"),
        (text("AB"), kind::CHAR, "'AB' is no value of CHAR"),
        (text(""), kind::CHAR, "'' is no value of CHAR"),
        (text("Ω"), kind::CHAR, "'Ω' is no value of CHAR"),
        (
            text("\u{1F600}"),
            kind::WCHAR,
            "'\u{1F600}' is no value of WCHAR",
        ),
        (
            text(&long),
            kind::WCHAR,
            &format!("'{}' is no value of WCHAR", &long[..40]),
        ),
    ] {
        for shape in [TypeShape::Elementary(kind), TypeShape::Subrange(kind)] {
            assert_eq!(
                declared_value(sample.clone(), &shape, None),
                Err(why.to_owned())
            );
        }
    }
    for (sample, kind, value) in [
        (Value::Int(127), kind::SINT, Value::SInt(127)),
        (Value::UInt(255), kind::BYTE, Value::Byte(255)),
        (Value::USInt(255), kind::BYTE, Value::Byte(255)),
        (text("\u{FF}"), kind::CHAR, Value::Char(255)),
        (text("\u{FFFF}"), kind::WCHAR, Value::WChar(0xFFFF)),
    ] {
        for shape in [TypeShape::Elementary(kind), TypeShape::Subrange(kind)] {
            assert_eq!(
                declared_value(sample.clone(), &shape, None),
                Ok(value.clone())
            );
        }
    }
}

/// The names and numbers of the enumeration `Mode`.
fn modes() -> IoEnumBinding {
    IoEnumBinding {
        type_name: "Mode".into(),
        variants: vec![("Idle".into(), 1), ("Running".into(), 2)],
    }
}

/// A point on the global `state` of the enumeration `Mode`.
fn state(access: OpcUaClientPointAccess) -> OpcUaClientBinding {
    OpcUaClientBinding {
        point: OpcUaClientPointConfig {
            var: "state".into(),
            node_id: "ns=2;i=1".into(),
            data_type: OpcUaDataType::String,
            access,
        },
        target: BoundGlobal("state".into()),
        shape: TypeShape::Enumeration {
            name: "Mode".into(),
            size: 2,
        },
        enumeration: Some(modes()),
    }
}

/// The client takes `value` from the node of `point` at `at_ms`.
fn report(
    client: &OpcUaSharedClientCache,
    point: &OpcUaClientPointConfig,
    value: Value,
    at_ms: u64,
) {
    client
        .apply_sample(
            OpcUaClientSample {
                var: point.var.clone(),
                node_id: point.node_id.clone(),
                data_type: point.data_type,
                access: point.access,
                value: Some(value),
                state: OpcUaClientConnectionState::Connected,
                last_seen_ms: Some(at_ms),
                detail: "a sample".into(),
            },
            at_ms,
        )
        .expect("a sample of the point");
}

/// Specification 11: a sample that the global's type has no value for faults its point with the
/// reason and leaves the global, and the next one that fits recovers it. The enumeration `Mode`
/// declares `Idle` and `Running`; the server reports `Runing`, then `RUNNING`. Catches a point that
/// stays green over a global that never changes, and one that stays faulted.
#[test]
fn a_name_that_the_enumeration_lacks_faults_the_point_until_one_fits() {
    let binding = state(OpcUaClientPointAccess::Read);
    let idle = modes().value_named("Idle").expect("a declared value");
    let mut bridge = OpcUaClientBridge::new(vec![binding.clone()]).expect("the point binds");
    let mut globals = NamedGlobals(BTreeMap::from([("state", idle.clone())]));
    let mut sample = |bridge: &mut OpcUaClientBridge, at_ms, name: &str| {
        report(&bridge.shared, &binding.point, text(name), at_ms);
        bridge
            .apply_inputs_compiled(&mut globals, at_ms)
            .expect("the scan goes on");
        let status = bridge.snapshot().point_statuses[0].clone();
        (globals.0["state"].clone(), status.state, status.detail)
    };

    let (held, state, detail) = sample(&mut bridge, 10, "Runing");
    assert_eq!(held, idle);
    assert_eq!(state, OpcUaClientConnectionState::Faulted);
    assert_eq!(detail, "OPC UA input 'state': 'Runing' is no value of Mode");
    let (held, state, _) = sample(&mut bridge, 20, "RUNNING");
    assert_eq!(Some(held), modes().value_named("Running"));
    assert_eq!(state, OpcUaClientConnectionState::Connected);
}

/// Specification 11: a sample that fits recovers its point, also one that the client takes while a
/// scan still refuses the one before. The scan finds `Runing` for `state`; as it writes `level`, the
/// server reports `Running`, which the next scan takes. Catches a point that the first scan faults
/// over the newer sample, for good, since a node reports a value once.
#[test]
fn a_sample_that_comes_while_a_scan_refuses_the_one_before_is_taken() {
    let state = state(OpcUaClientPointAccess::Read);
    let level = OpcUaClientBinding {
        point: OpcUaClientPointConfig {
            var: "level".into(),
            node_id: "ns=2;i=2".into(),
            data_type: OpcUaDataType::Int16,
            access: OpcUaClientPointAccess::Read,
        },
        target: BoundGlobal("level".into()),
        shape: TypeShape::Elementary(kind::INT),
        enumeration: None,
    };
    let idle = modes().value_named("Idle").expect("a declared value");
    let mut bridge =
        OpcUaClientBridge::new(vec![level.clone(), state.clone()]).expect("the points bind");
    let client = bridge.shared.clone();
    let mut globals = NamedGlobals(BTreeMap::from([
        ("level", Value::Int(0)),
        ("state", idle.clone()),
    ]));
    report(&client, &level.point, Value::Int(5), 10);
    report(&client, &state.point, text("Runing"), 10);

    bridge
        .apply_inputs_compiled(
            &mut Interrupted {
                globals: &mut globals,
                meanwhile: Some(Box::new(|| {
                    report(&client, &state.point, text("Running"), 11);
                })),
            },
            10,
        )
        .expect("the scan goes on");
    assert_eq!(globals.0["level"], Value::Int(5));
    assert_eq!(globals.0["state"], idle);
    bridge
        .apply_inputs_compiled(&mut globals, 20)
        .expect("the scan goes on");
    assert_eq!(
        Some(globals.0["state"].clone()),
        modes().value_named("Running")
    );
}

/// An online change that renames an enumeration member starts the point anew. Comparing only the
/// enumeration's name and size would send the old name to the server.
#[test]
fn a_changed_enumeration_drops_the_old_name() {
    let mut binding = state(OpcUaClientPointAccess::ReadWrite);
    let mut bridge = OpcUaClientBridge::new(vec![binding.clone()]).expect("the point");
    let idle = modes().value_named("Idle").expect("Idle");
    let mut globals = NamedGlobals(BTreeMap::from([("state", idle)]));
    bridge.program_started(&mut globals);
    globals
        .0
        .insert("state", modes().value_named("Running").expect("Running"));
    bridge
        .capture_outputs_compiled(&mut globals, 1)
        .expect("the write");
    bridge.rebind(vec![binding.clone()]);
    assert!(bridge.pending_write("state").is_some());

    let modes = binding.enumeration.as_mut().expect("Mode");
    modes.variants[1].0 = "Active".into();
    globals
        .0
        .insert("state", modes.value_named("Active").expect("Active"));
    bridge.rebind(vec![binding]);
    bridge.note_starting_values(&mut globals);
    bridge
        .capture_outputs_compiled(&mut globals, 2)
        .expect("the first scan");
    assert_eq!(bridge.pending_write("state"), None);
}

/// A node gets the name the program writes, even for the same number. Comparing numbers alone
/// would leave `Idle` at the server after the program wrote `Stopped`.
#[test]
fn a_new_name_of_the_same_number_goes_to_the_node() {
    let binding = state(OpcUaClientPointAccess::ReadWrite);
    let idle = modes().value_named("Idle").expect("a declared value");
    let mut bridge = OpcUaClientBridge::new(vec![binding.clone()]).expect("the point binds");
    let mut globals = NamedGlobals(BTreeMap::from([("state", idle)]));
    let scan_end = |bridge: &mut OpcUaClientBridge, globals: &mut NamedGlobals| {
        bridge
            .capture_outputs_compiled(globals, 10)
            .expect("the scan goes on");
        bridge.pending_write("state").map(|value| match value {
            Value::Enum(value) => value.variant_name().to_string(),
            other => panic!("{other:?} is no value of Mode"),
        })
    };
    report(&bridge.shared, &binding.point, text("Idle"), 10);
    bridge
        .apply_inputs_compiled(&mut globals, 10)
        .expect("the scan goes on");
    assert_eq!(scan_end(&mut bridge, &mut globals), None);

    let stopped = EnumValue::from_canonical_parts("Mode".into(), "Stopped".into(), 1);
    globals.0.insert("state", Value::Enum(Box::new(stopped)));
    assert_eq!(
        scan_end(&mut bridge, &mut globals).as_deref(),
        Some("Stopped")
    );
}

/// Specification 11: a null text is an empty one. Catches a program that gets the six characters
/// `[null]`, by which the OPC UA library shows it.
#[cfg(feature = "opcua-wire")]
#[test]
fn a_null_text_is_an_empty_one() {
    use ::opcua::types::{UAString, Variant};
    let null = from_wire_variant(&Variant::String(UAString::null()));
    assert_eq!(null, Some(OpcUaVariant::String(String::new())));
}
