//! The scan's side of a connection (specification 51 §5 items 3 to 5): before a scan, each read
//! point whose quality is `Good` writes its latest value to its global, and each point writes its
//! quality to `<var>_quality` when the program declares one; after a scan, each write point whose
//! global differs from the value last handed over is handed to the worker, and the latest value
//! wins. The program's globals are reached by name, as the ADS client's points are.

use std::sync::Arc;
use std::time::Duration;

use smol_str::SmolStr;
use trust_runtime_core::native::variables::CompiledVariables;
use trust_s7::point::PointType;

use super::config::{Access, S7Connection};
use super::shared::{Quality, Shared};
use super::values;
use crate::runtime::BoundGlobal;
use crate::value::{EnumValue, Value};

/// One point bound to the program's global.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Binding {
    /// The point, by its place in the connection's points.
    pub point: usize,
    /// The point's type, which gives the layout of its bytes.
    pub ty: PointType,
    /// What the runtime does with the point.
    pub access: Access,
    /// The global the point reads into or writes from.
    pub target: BoundGlobal,
    /// The global `<var>_quality` and the name of its `Comm.S7Quality` type, when the program
    /// declares one.
    pub quality: Option<(BoundGlobal, SmolStr)>,
}

/// A connection's points as the scan reaches them.
pub(crate) struct Bridge {
    bindings: Vec<Binding>,
    shared: Arc<Shared>,
    /// How old a good answer may be before the point is `Stale`: `cycle_ms` plus `timeout_ms`.
    limit: Duration,
    /// The bytes last handed over for each point, by the point's place; none for a read point
    /// and for a write point not yet handed over.
    handed: Vec<Option<Vec<u8>>>,
}

impl Bridge {
    /// The bridge of `connection`'s `bindings`, which reach `shared`.
    pub(crate) fn new(
        connection: &S7Connection,
        bindings: Vec<Binding>,
        shared: Arc<Shared>,
    ) -> Self {
        Self {
            bindings,
            shared,
            limit: connection.cycle() + connection.timeout(),
            handed: vec![None; connection.points.len()],
        }
    }

    /// The shared state the bridge reaches.
    pub(crate) const fn shared(&self) -> &Arc<Shared> {
        &self.shared
    }

    /// Before a scan, after the inputs: the points' qualities and the read points' values reach
    /// the program (§5 items 3 and 5).
    ///
    /// `changed`, when given, takes the name of each global whose value the runtime changed, a
    /// point's quality before its value, for a cycle trace (§12 item 3).
    pub(crate) fn apply_inputs(
        &self,
        variables: &mut dyn CompiledVariables,
        mut changed: Option<&mut Vec<SmolStr>>,
    ) {
        let now = self.shared.now_ms();
        let readings: Vec<_> = {
            let state = self.shared.lock();
            self.bindings
                .iter()
                .map(|binding| state.reading(binding.point, now, self.limit))
                .collect()
        };
        for (binding, reading) in self.bindings.iter().zip(readings) {
            if let Some((target, type_name)) = &binding.quality {
                let (name, value) = reading.quality.name_and_value();
                let quality = Value::Enum(Box::new(EnumValue::from_canonical_parts(
                    type_name.clone(),
                    SmolStr::new(name),
                    value,
                )));
                put(variables, target.name(), &quality, changed.as_deref_mut());
            }
            if binding.access == Access::Read
                && reading.quality == Quality::Good
                && let Some(value) = reading
                    .bytes
                    .and_then(|bytes| values::decode(binding.ty, &bytes))
            {
                put(
                    variables,
                    binding.target.name(),
                    &value,
                    changed.as_deref_mut(),
                );
            }
        }
    }

    /// After a scan, before the outputs: each write point whose global differs from the value last
    /// handed over is handed to the worker (§5 item 4).
    pub(crate) fn capture_outputs(&mut self, variables: &dyn CompiledVariables) {
        let mut changed = false;
        for binding in self
            .bindings
            .iter()
            .filter(|binding| binding.access == Access::Write)
        {
            let Some(bytes) = variables
                .read_named(binding.target.name())
                .ok()
                .and_then(|value| values::encode(binding.ty, &value))
            else {
                continue;
            };
            let handed = &mut self.handed[binding.point];
            if handed.as_deref() != Some(bytes.as_slice()) {
                *handed = Some(bytes.clone());
                self.shared.lock().hand_over(binding.point, bytes);
                changed = true;
            }
        }
        if changed {
            self.shared.notify();
        }
    }
}

/// Writes `value` into the global `name`. A global that the program no longer declares, after an
/// online change, is left as it is: the binding was checked when the program started. `changed`,
/// when given, takes `name` when the write changed what the global holds (§12 item 3).
fn put(
    variables: &mut dyn CompiledVariables,
    name: &str,
    value: &Value,
    changed: Option<&mut Vec<SmolStr>>,
) {
    let held = changed
        .is_some()
        .then(|| variables.read_named(name).ok())
        .flatten();
    if variables.write_named(name, value).is_err() {
        return;
    }
    if let (Some(changed), Some(held)) = (changed, held)
        && !same(&held, value)
    {
        changed.push(SmolStr::new(name));
    }
}

/// Whether `held` and `written` are the same value of the global: for a quality, the same member
/// of its enumeration, whatever name the type is given.
fn same(held: &Value, written: &Value) -> bool {
    match (held, written) {
        (Value::Enum(held), Value::Enum(written)) => {
            held.numeric_value() == written.numeric_value()
        }
        _ => held == written,
    }
}

#[cfg(test)]
mod tests;
