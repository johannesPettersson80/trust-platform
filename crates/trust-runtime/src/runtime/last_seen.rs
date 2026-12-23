//! What a protocol client last saw in the globals of its points, by which it tells a change of the
//! runtime's side from the device's own value (specification 11, "Points that are read and written").

use std::collections::BTreeMap;

use smol_str::SmolStr;

/// By a point's name, what the device would get of the value that the client last saw in the point's
/// global: none of a value that no device gets, such as a `REAL` that is not finite. A point has no
/// entry until the client first looks at its global after the program's start.
#[derive(Debug, Clone)]
pub(crate) struct LastSeen<V>(BTreeMap<SmolStr, Option<V>>);

impl<V: Clone + PartialEq> LastSeen<V> {
    pub(crate) const fn new() -> Self {
        Self(BTreeMap::new())
    }

    /// Whether the global of `point`, which holds `held` now, was changed since the client last saw it.
    /// What it holds at the first look is the start's value, which is no change.
    pub(crate) fn changed(&mut self, point: &str, held: &Option<V>) -> bool {
        if let Some(seen) = self.0.get(point) {
            return seen != held;
        }
        self.note(point, held.clone());
        false
    }

    /// Whether the client last saw `held` in the global of `point`.
    pub(crate) fn holds(&self, point: &str, held: &Option<V>) -> bool {
        self.0.get(point) == Some(held)
    }

    /// The global of `point` holds `held`: the client put it there, or takes it as the point's output.
    pub(crate) fn note(&mut self, point: &str, held: Option<V>) {
        self.0.insert(SmolStr::new(point), held);
    }

    /// The global of `point` begins anew, as at a start of the program.
    pub(crate) fn forget(&mut self, point: &str) {
        self.0.remove(point);
    }

    /// The program starts again: every global begins anew.
    pub(crate) fn forget_all(&mut self) {
        self.0.clear();
    }
}
