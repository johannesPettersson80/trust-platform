//! A number that the enumeration of a point's global does not declare (specification 11, "ADS
//! client configuration and activation"). The numbers that it declares are tested over a compiled
//! program (`runtime/compiled/link_change/tests/points_by_type.rs`).

use std::collections::BTreeMap;

use trust_ads_core::{
    AdsDataTypeDescriptor, ArrayDimension, IecDataType, PointAccess, PointQuality, QualityState,
    UpdateMode,
};
use trust_runtime_core::io_image::IoEnumBinding;

use super::super::*;
use super::{device_value, program_value};
use crate::ads::{AdsNotificationMode, AdsPointAddress};
use crate::runtime::{Interrupted, NamedGlobals};
use crate::value::ArrayValue;

/// A point on the global `name` of the type `data_type`, whose enumeration has the names `modes`.
fn binding(
    name: &str,
    data_type: AdsDataTypeDescriptor,
    modes: Option<&IoEnumBinding>,
    quality: Option<&str>,
) -> AdsBinding {
    AdsBinding {
        point: AdsPointConfig {
            point_name: name.into(),
            address: AdsPointAddress::Symbol(format!("MAIN.{name}")),
            data_type,
            access: PointAccess::Read,
            mode: UpdateMode::Poll,
            notification_mode: AdsNotificationMode::OnChange,
            allow_retain_read: false,
        },
        enumeration: modes.cloned(),
        target: BoundGlobal(name.into()),
        quality_target: quality.map(|name| BoundGlobal(name.into())),
        retain: false,
    }
}

/// Specification 11: a number that the enumeration does not declare gives the point the quality
/// error with the reason and leaves the global, in one element of an array as well, and the next
/// value that fits is taken. The program sees the quality in the scan that refuses the number.
/// `Mode` declares 1 and 2; the device gives 7, or 65531 in the second element, the bits of -5.
/// Catches a point that stays good over a global that never changes, for the tools or for the
/// program alone, an array that takes the elements before the bad one, and a point that never
/// recovers.
#[test]
fn a_number_that_the_enumeration_lacks_is_a_quality_error_until_one_fits() {
    let modes = IoEnumBinding {
        type_name: "Mode".into(),
        variants: vec![("Idle".into(), 1), ("Running".into(), 2)],
    };
    let value = |number| modes.value_of(number).expect("a declared value");
    let array = |elements: Vec<Value>| {
        Value::Array(Box::new(ArrayValue::from_canonical_parts(
            elements,
            vec![(1, 2)],
        )))
    };
    let (int, uint) = (
        AdsDataTypeDescriptor::scalar("INT", IecDataType::Int),
        AdsDataTypeDescriptor::scalar("ARRAY [1..2] OF UINT", IecDataType::Uint)
            .with_dimensions(vec![ArrayDimension { lower: 1, upper: 2 }]),
    );
    let uints = |numbers: [u16; 2]| array(numbers.map(Value::UInt).to_vec());
    for (data_type, before, bad, why, good, after) in [
        (
            int,
            value(1),
            Value::Int(7),
            "ADS input 'state': 7 is no value of Mode",
            Value::Int(2),
            value(2),
        ),
        (
            uint,
            array(vec![value(1), value(1)]),
            uints([2, 65531]),
            "ADS input 'state': 65531 is no value of Mode",
            uints([2, 1]),
            array(vec![value(2), value(1)]),
        ),
    ] {
        let state = binding("state", data_type, Some(&modes), Some("state_quality"));
        let mut bridge = AdsConnectionBridge::new(vec![state]).expect("the point binds");
        let mut globals = NamedGlobals(BTreeMap::from([
            ("state", before.clone()),
            ("state_quality", quality_value(QualityState::Stale)),
        ]));

        bridge.shared.set_value("state", bad);
        bridge.shared.set_quality("state", PointQuality::good(10));
        bridge
            .apply_inputs_compiled(&mut globals, 10)
            .expect("the scan goes on");
        assert_eq!(globals.0["state"], before);
        assert_eq!(
            globals.0["state_quality"],
            quality_value(QualityState::Error)
        );
        let quality = bridge.status("state").expect("the point's status").quality;
        assert_eq!(quality.state, QualityState::Error);
        assert_eq!(quality.detail.as_deref(), Some(why));

        bridge.shared.set_value("state", good);
        bridge.shared.set_quality("state", PointQuality::good(20));
        bridge
            .apply_inputs_compiled(&mut globals, 20)
            .expect("the scan goes on");
        assert_eq!(globals.0["state"], after);
        assert_eq!(
            globals.0["state_quality"],
            quality_value(QualityState::Good)
        );
        let quality = bridge.status("state").expect("the point's status").quality;
        assert_eq!(quality.state, QualityState::Good);
    }
}

/// Specification 11: the point's type gives the bits of the number, whichever sign the enumeration's
/// base has. 16#FFFB is -5 for an `INT` and 65531 for a `UINT`, 16#9C40 is -25536 and 40000. The device
/// gets the number back in the point's type, and a refusal tells the number that the device gave. Catches
/// a point that finds the numbers of one sign alone, and -7 told as 65529.
#[test]
fn a_number_finds_its_value_whatever_the_signs_of_the_two_types() {
    let modes = |name: &str, number| IoEnumBinding {
        type_name: "Mode".into(),
        variants: vec![(name.into(), number)],
    };
    let (reverse, full) = (modes("Reverse", -5), modes("Full", 40_000));
    let int = AdsDataTypeDescriptor::scalar("INT", IecDataType::Int);
    let uint = AdsDataTypeDescriptor::scalar("UINT", IecDataType::Uint);
    for (point, modes, name, number) in [
        (&int, &reverse, "Reverse", Value::Int(-5)),
        (&uint, &reverse, "Reverse", Value::UInt(65_531)),
        (&uint, &full, "Full", Value::UInt(40_000)),
        (&int, &full, "Full", Value::Int(-25_536)),
    ] {
        let value = program_value(point, modes, &number).expect("a declared value");
        assert_eq!(Some(&value), modes.value_named(name).as_ref());
        assert_eq!(device_value(point, &value), number);
    }
    for (point, number, why) in [
        (&int, Value::Int(-7), "-7 is no value of Mode"),
        (&uint, Value::UInt(65_529), "65529 is no value of Mode"),
    ] {
        assert_eq!(program_value(point, &full, &number), Err(why.to_owned()));
    }
}

/// Specification 11: a value that fits recovers its point, also one that the client takes while a scan
/// still refuses the one before. The scan finds 7 for `state`; as it writes `level`, the device gives
/// 2, which the next scan takes. Catches a point that the first scan gives an error over the newer
/// value, for good, since a device notifies a value once.
#[test]
fn a_value_that_comes_while_a_scan_refuses_the_one_before_is_taken() {
    let modes = IoEnumBinding {
        type_name: "Mode".into(),
        variants: vec![("Idle".into(), 1), ("Running".into(), 2)],
    };
    let int = || AdsDataTypeDescriptor::scalar("INT", IecDataType::Int);
    let mut bridge = AdsConnectionBridge::new(vec![
        binding("level", int(), None, None),
        binding("state", int(), Some(&modes), None),
    ])
    .expect("the points bind");
    let client = bridge.shared.clone();
    let give = |name: &str, number: i16, at_ms: u64| {
        client.set_value(name, Value::Int(number));
        client.set_quality(name, PointQuality::good(at_ms));
    };
    let idle = modes.value_of(1).expect("a declared value");
    let mut globals = NamedGlobals(BTreeMap::from([
        ("level", Value::Int(0)),
        ("state", idle.clone()),
    ]));
    give("level", 5, 10);
    give("state", 7, 10);

    bridge
        .apply_inputs_compiled(
            &mut Interrupted {
                globals: &mut globals,
                meanwhile: Some(Box::new(|| give("state", 2, 11))),
            },
            10,
        )
        .expect("the scan goes on");
    assert_eq!(globals.0["level"], Value::Int(5));
    assert_eq!(globals.0["state"], idle);
    bridge
        .apply_inputs_compiled(&mut globals, 20)
        .expect("the scan goes on");
    assert_eq!(Some(globals.0["state"].clone()), modes.value_of(2));
}
