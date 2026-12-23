//! What a protocol client last saw in the globals of its points, by which it tells a change of the
//! runtime's side from the device's own value (specification 11, "Points that are read and written").

use std::collections::BTreeMap;

use smol_str::SmolStr;
use trust_runtime_core::native::memory::TypeShape;

use super::{BoundGlobal, GlobalPort};

/// By a point's name, what the device would get of the value that the client last saw in the point's
/// global. A shared point starts with the program's value before a tool or the first scan can change it.
/// A value that no device gets, such as a non-finite `REAL`, is recorded as `None`.
#[derive(Debug, Clone)]
pub(crate) struct LastSeen<V> {
    values: BTreeMap<SmolStr, Option<V>>,
    // The type shape identifies the base of a subrange but omits its bounds.
    bounds: BTreeMap<SmolStr, (i64, i64)>,
}

impl<V: PartialEq> LastSeen<V> {
    pub(crate) const fn new() -> Self {
        Self {
            values: BTreeMap::new(),
            bounds: BTreeMap::new(),
        }
    }

    /// At a start or a change, take the bounds from the installed program. A new range starts
    /// afresh even when the point's base type did not change.
    pub(crate) fn begins(
        &mut self,
        point: &str,
        target: &BoundGlobal,
        shape: &TypeShape,
        port: &(impl GlobalPort + ?Sized),
    ) -> bool {
        let scalar = match shape {
            TypeShape::Array { element, .. } => element.as_ref(),
            other => other,
        };
        if matches!(scalar, TypeShape::Subrange(_)) {
            let bounds = port.subrange(target);
            if bounds.is_none() || self.bounds.get(point).copied() != bounds {
                self.forget(point);
                if let Some(bounds) = bounds {
                    self.bounds.insert(SmolStr::new(point), bounds);
                }
            }
        }
        !self.values.contains_key(point)
    }

    /// Whether the global of `point`, which holds `held` now, was changed since the client last saw it.
    pub(crate) fn changed(&self, point: &str, held: &Option<V>) -> bool {
        self.values.get(point).is_some_and(|seen| seen != held)
    }

    /// Whether the client last saw `held` in the global of `point`.
    pub(crate) fn holds(&self, point: &str, held: &Option<V>) -> bool {
        self.values.get(point) == Some(held)
    }

    /// What the global holds at a start, after an input or at the end of a scan.
    pub(crate) fn note(&mut self, point: &str, held: Option<V>) {
        self.values.insert(SmolStr::new(point), held);
    }

    /// The global of `point` begins anew, as at a start of the program.
    pub(crate) fn forget(&mut self, point: &str) {
        self.values.remove(point);
        self.bounds.remove(point);
    }

    /// The program starts again: every global begins anew.
    pub(crate) fn forget_all(&mut self) {
        self.values.clear();
        self.bounds.clear();
    }
}
