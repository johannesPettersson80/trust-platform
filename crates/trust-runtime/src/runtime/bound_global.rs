//! The global a protocol client's point reads into or writes from, and the program's globals at a
//! scan boundary as the client reaches them (specification 11's ADS and OPC UA clients;
//! specification 44 §13.3): the global's name, which the program's symbol table resolves at each
//! access.

use smol_str::SmolStr;
use trust_runtime_core::native::image::Image;
use trust_runtime_core::native::memory::subrange_bounds;
use trust_runtime_core::native::reflect::{array_shape, resolve_path};
use trust_runtime_core::native::variables::CompiledVariables;

use crate::error::RuntimeError;
use crate::value::Value;

/// The global a protocol client's point is bound to, by its declared name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BoundGlobal(pub SmolStr);

impl BoundGlobal {
    /// The global's declared name.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.0
    }
}

/// The program's globals at a scan boundary, as a protocol client reads and writes them.
pub(crate) trait GlobalPort {
    /// The value of the global `target`.
    fn read(&mut self, target: &BoundGlobal) -> Result<Value, RuntimeError>;

    /// Writes `value` to the global `target`.
    fn write(&mut self, target: &BoundGlobal, value: Value) -> Result<(), RuntimeError>;

    /// Bounds of a subrange global or of its array elements, when the port has a type table.
    fn subrange(&self, _target: &BoundGlobal) -> Option<(i64, i64)> {
        None
    }
}

/// A compiled program's variables at the boundaries of its scan (specification 44 §13.3).
impl<V: CompiledVariables + ?Sized> GlobalPort for V {
    fn read(&mut self, target: &BoundGlobal) -> Result<Value, RuntimeError> {
        self.read_named(target.name())
    }

    fn write(&mut self, target: &BoundGlobal, value: Value) -> Result<(), RuntimeError> {
        self.write_named(target.name(), &value)
    }

    fn subrange(&self, target: &BoundGlobal) -> Option<(i64, i64)> {
        let image = self.program_image();
        let index = resolve_path(&image, target.name()).ok()?.type_index;
        point_bounds(&image, index).ok().flatten()
    }
}

/// An array's shape names the base type of a subrange but omits its limits.
pub(super) fn point_bounds(
    image: &Image<'_>,
    index: u32,
) -> Result<Option<(i64, i64)>, RuntimeError> {
    let element = array_shape(image, index)?.map_or(index, |array| array.element);
    subrange_bounds(image, element)
}

/// The program's globals as a protocol client writes them, with the names of those whose value a
/// write changed, for a cycle trace (specification 48 RU-59).
pub(crate) struct NotingPort<'a> {
    pub(crate) variables: &'a mut dyn CompiledVariables,
    /// Takes the names; none while nothing records the cycle.
    pub(crate) changed: Option<&'a mut Vec<SmolStr>>,
}

impl GlobalPort for NotingPort<'_> {
    fn read(&mut self, target: &BoundGlobal) -> Result<Value, RuntimeError> {
        self.variables.read_named(target.name())
    }

    fn write(&mut self, target: &BoundGlobal, value: Value) -> Result<(), RuntimeError> {
        write_noted(self.variables, target, &value, self.changed.as_deref_mut())
    }
}

/// Writes `value` into the global `target`. `changed`, when given, takes the global's name when
/// the write changed what the global holds.
pub(crate) fn write_noted(
    variables: &mut dyn CompiledVariables,
    target: &BoundGlobal,
    value: &Value,
    changed: Option<&mut Vec<SmolStr>>,
) -> Result<(), RuntimeError> {
    let held = changed
        .is_some()
        .then(|| variables.read_named(target.name()));
    variables.write_named(target.name(), value)?;
    if let (Some(changed), Some(held)) = (changed, held)
        && !held.is_ok_and(|held| same(&held, value))
    {
        changed.push(target.0.clone());
    }
    Ok(())
}

/// A trace keeps the stored bits of floating-point values and the number of an enumeration member.
fn same(held: &Value, written: &Value) -> bool {
    match (held, written) {
        (Value::Real(held), Value::Real(written)) => held.to_bits() == written.to_bits(),
        (Value::LReal(held), Value::LReal(written)) => held.to_bits() == written.to_bits(),
        (Value::Array(held), Value::Array(written)) => {
            held.dimensions() == written.dimensions()
                && held.elements().len() == written.elements().len()
                && held
                    .elements()
                    .iter()
                    .zip(written.elements())
                    .all(|(held, written)| same(held, written))
        }
        (Value::Enum(held), Value::Enum(written)) => {
            held.numeric_value() == written.numeric_value()
        }
        _ => held == written,
    }
}

/// A stand-in for a compiled program's globals in the protocol clients' tests.
#[cfg(test)]
pub(crate) mod test_support {
    use std::collections::BTreeMap;

    use trust_runtime_core::io_address::IoAddress;
    use trust_runtime_core::native::image::Image;
    use trust_runtime_core::native::reflect::Located;
    use trust_runtime_core::native::variables::CompiledVariables;

    use super::{BoundGlobal, GlobalPort};
    use crate::error::RuntimeError;
    use crate::value::Value;

    /// The globals of a stand-in compiled program, by the names its symbol table would resolve; it
    /// holds no retained label, instance or process image.
    pub(crate) struct NamedGlobals(pub(crate) BTreeMap<&'static str, Value>);

    impl CompiledVariables for NamedGlobals {
        fn read_named(&self, name: &str) -> Result<Value, RuntimeError> {
            self.0
                .get(name)
                .cloned()
                .ok_or_else(|| RuntimeError::UndefinedVariable(name.into()))
        }

        fn write_named(&mut self, name: &str, value: &Value) -> Result<(), RuntimeError> {
            let slot = self
                .0
                .get_mut(name)
                .ok_or_else(|| RuntimeError::UndefinedVariable(name.into()))?;
            *slot = value.clone();
            Ok(())
        }

        fn write_retained(&mut self, label: &str, _value: &Value) -> Result<(), RuntimeError> {
            Err(RuntimeError::UndefinedVariable(label.into()))
        }

        fn write_member(
            &mut self,
            _instance: u32,
            member: &str,
            _value: &Value,
        ) -> Result<(), RuntimeError> {
            Err(RuntimeError::UndefinedField(member.into()))
        }

        fn write_image(&mut self, _address: &IoAddress, _value: Value) -> Result<(), RuntimeError> {
            Err(RuntimeError::InvalidExecutionState)
        }

        fn program_image(&self) -> Image<'_> {
            unreachable!("the stand-in holds globals by name, without a program image")
        }

        fn read_located(&self, _at: &Located) -> Result<Value, RuntimeError> {
            Err(RuntimeError::InvalidExecutionState)
        }

        fn write_located(&mut self, _at: &Located, _value: &Value) -> Result<(), RuntimeError> {
            Err(RuntimeError::InvalidExecutionState)
        }
    }

    /// The globals of a stand-in program beside whose scan a client goes on: `meanwhile` runs as the
    /// scan writes the first of them.
    pub(crate) struct Interrupted<'a> {
        pub(crate) globals: &'a mut NamedGlobals,
        pub(crate) meanwhile: Option<Box<dyn FnOnce() + 'a>>,
    }

    impl GlobalPort for Interrupted<'_> {
        fn read(&mut self, target: &BoundGlobal) -> Result<Value, RuntimeError> {
            self.globals.read(target)
        }

        fn write(&mut self, target: &BoundGlobal, value: Value) -> Result<(), RuntimeError> {
            if let Some(meanwhile) = self.meanwhile.take() {
                meanwhile();
            }
            self.globals.write(target, value)
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::test_support::NamedGlobals;
    use super::{write_noted, BoundGlobal};
    use crate::value::{ArrayValue, EnumValue, Value};

    /// A trace keeps the sign of zero, also in an array. Numeric equality would hide the first write
    /// and leave positive zero in the replay.
    #[test]
    fn a_trace_records_a_change_of_the_sign_of_zero_once() {
        let array = |value| {
            Value::Array(Box::new(ArrayValue::from_canonical_parts(
                vec![value],
                vec![(1, 1)],
            )))
        };
        let target = BoundGlobal("speed".into());
        for (start, written) in [
            (Value::Real(0.0), Value::Real(-0.0)),
            (Value::LReal(0.0), Value::LReal(-0.0)),
            (array(Value::Real(0.0)), array(Value::Real(-0.0))),
            (array(Value::LReal(0.0)), array(Value::LReal(-0.0))),
        ] {
            let mut globals = NamedGlobals(BTreeMap::from([("speed", start)]));
            let mut changed = Vec::new();
            for _ in 0..2 {
                write_noted(&mut globals, &target, &written, Some(&mut changed))
                    .expect("the global takes the value");
            }
            assert_eq!(changed, ["speed"], "{written:?}");
        }
    }

    /// Specification 48 RU-59: a cycle trace holds the writes of a link that changed a variable. The
    /// program spells the type of a point's quality `Ads_Quality` and holds `Good`; the ADS client
    /// writes `ADS_QUALITY`. `Good` over `Good` is no change, `Error` is one. Catches a change in every
    /// cycle of a trace because two spellings of one type compare as two types.
    #[test]
    fn the_same_member_of_an_enumeration_is_no_change_however_its_type_is_spelled() {
        let quality = |spelled: &str, member: &str, number: i64| {
            Value::Enum(Box::new(EnumValue::from_canonical_parts(
                spelled.into(),
                member.into(),
                number,
            )))
        };
        let target = BoundGlobal("speed_quality".into());
        for (member, number, expected) in [("Good", 1, vec![]), ("Error", 2, vec!["speed_quality"])]
        {
            let mut globals = NamedGlobals(BTreeMap::from([(
                "speed_quality",
                quality("Ads_Quality", "Good", 1),
            )]));
            let mut changed = Vec::new();
            let written = quality("ADS_QUALITY", member, number);
            write_noted(&mut globals, &target, &written, Some(&mut changed))
                .expect("the global takes the value");
            assert_eq!(changed, expected, "{member}");
        }
    }
}
