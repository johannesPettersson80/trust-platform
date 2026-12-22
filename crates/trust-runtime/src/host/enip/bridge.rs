//! The scan's side of a connection's cyclic exchange (specification 50 §5): the globals its
//! points bind, what the runtime puts into them after the inputs are read and takes from them
//! before the outputs are written, and the link the connection shows. The scan only takes what the
//! worker holds and leaves what waits to be written, so it never waits for the network.

use std::sync::Arc;
use std::time::Instant;

use smol_str::SmolStr;
use trust_enip::cause::Cause;
use trust_runtime_core::native::memory::TypeShape;
use trust_runtime_core::native::variables::CompiledVariables;
use trust_runtime_services::events::EnipRecord;

use super::config::{Access, EnipConnection};
use super::cyclic::{Phase, Quality, Shared};
use super::failure::Failure;
use super::layout::{is_finite, Layout};
use crate::error::RuntimeError;
use crate::runtime::{BoundGlobal, GlobalPort};
use crate::value::{EnumValue, Value};
use crate::CompiledRuntime;

/// The name of the enumeration of a point's quality (§5 item 3), without its namespace.
const QUALITY_TYPE: &str = "PointQuality";

/// A point's globals and how its value lies over the tag's bytes.
#[derive(Debug, Clone)]
pub struct Binding {
    global: BoundGlobal,
    quality: Option<BoundGlobal>,
    layout: Layout,
}

impl Binding {
    /// How the point's global lies over the tag's bytes.
    #[must_use]
    pub fn layout(&self) -> &Layout {
        &self.layout
    }
}

#[cfg(test)]
impl Binding {
    /// The binding of the globals `global` and, when given, `quality` of a stand-in program.
    pub(super) fn of(global: &str, quality: Option<&str>, layout: Layout) -> Self {
        Self {
            global: BoundGlobal(SmolStr::new(global)),
            quality: quality.map(|name| BoundGlobal(SmolStr::new(name))),
            layout,
        }
    }
}

/// Whether `shape` is `Comm.PointQuality`, wherever the namespace puts it.
fn is_point_quality(shape: &TypeShape) -> bool {
    matches!(shape, TypeShape::Enumeration { name, .. }
        if name.rsplit('.').next().is_some_and(|last| last.eq_ignore_ascii_case(QUALITY_TYPE)))
}

/// The bindings of a connection's points (§5 item 3): each `var` names a global of the program
/// whose type a point can take, and a global `<var>_quality`, when the program declares one, is
/// of type `Comm.PointQuality`.
///
/// # Errors
///
/// The first point that fails, named, with why.
pub fn resolve(
    program: &CompiledRuntime,
    points: &[super::config::EnipPoint],
) -> Result<Vec<Binding>, String> {
    points
        .iter()
        .map(|point| {
            let global = program.global(&point.var).ok_or_else(|| {
                format!(
                    "point '{}': the program declares no global named '{}'",
                    point.var, point.var
                )
            })?;
            let layout = Layout::of(&global.shape).map_err(|why| {
                format!("point '{}' of type {}: {why}", point.var, global.type_name)
            })?;
            let quality_name = format!("{}_quality", point.var);
            let quality = match program.global(&quality_name) {
                Some(quality) if is_point_quality(&quality.shape) => {
                    Some(BoundGlobal(quality.name))
                }
                Some(quality) => {
                    return Err(format!(
                        "point '{}': '{quality_name}' must be of type Comm.PointQuality, it is {}",
                        point.var, quality.type_name
                    ));
                }
                None => None,
            };
            Ok(Binding {
                global: BoundGlobal(global.name),
                quality,
                layout,
            })
        })
        .collect()
}

/// What the scan keeps of a point.
#[derive(Debug)]
struct Slot {
    global: BoundGlobal,
    access: Access,
    /// Whether the global is a `REAL` or a `LREAL`, which is written only when finite.
    float: bool,
    /// The value that the global held when the runtime last put into it or took from it: a
    /// change from it is the program's (§5 item 4).
    baseline: Option<Value>,
    quality: Option<QualitySlot>,
}

/// A point's `<var>_quality` global.
#[derive(Debug)]
struct QualitySlot {
    global: BoundGlobal,
    /// The name of the enumeration the global is of, which a written value names; known at the
    /// first write, from the value the global holds.
    type_name: Option<SmolStr>,
    /// The quality last written.
    written: Option<Quality>,
}

/// How a connection stands, as its link shows it (§9).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Standing {
    /// Connecting or registering its session.
    Connecting,
    /// The session is open and no point is in `Error`.
    Connected,
    /// The session is open and a point is in `Error`.
    Degraded,
    /// After a failure, until it connects again.
    Failed,
}

/// A connection's link as `Comm.Link` shows it (§9).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Link {
    /// `enip:` and the connection's name.
    pub name: String,
    /// How it stands.
    pub standing: Standing,
    /// The latest failure's text; empty without one.
    pub last_error: String,
    /// The cause of the latest failure.
    pub cause: Cause,
    /// The link summed up in words.
    pub detail: String,
}

/// The scan's side of one connection.
#[derive(Debug)]
pub struct Bridge {
    shared: Arc<Shared>,
    points: Vec<Slot>,
}

impl Bridge {
    /// The bridge of the connection that `shared` runs, its points bound by `bindings`, in the
    /// same order.
    #[must_use]
    pub fn new(shared: Arc<Shared>, bindings: Vec<Binding>) -> Self {
        let points = shared
            .config
            .points
            .iter()
            .zip(bindings)
            .map(|(point, binding)| Slot {
                global: binding.global,
                access: point.access,
                float: binding.layout.is_float(),
                baseline: None,
                quality: binding.quality.map(|global| QualitySlot {
                    global,
                    type_name: None,
                    written: None,
                }),
            })
            .collect();
        Self { shared, points }
    }

    /// The connection's name.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.shared.config.name
    }

    /// The destination of this worker's active configuration.
    pub(crate) fn address(&self) -> String {
        let config = &self.shared.config;
        format!("{}:{}", config.host, config.port)
    }

    /// Puts each point's latest value into its global and its quality into its `_quality`
    /// global, after the scan's inputs are read (§5 item 4). A point whose value is not there
    /// yet, or is older than the quality allows, keeps the global's last value, and a
    /// `read_write` point does not overwrite the global while the program's write waits.
    ///
    /// `changed`, when given, takes the name of each global whose value the runtime changed, a
    /// point's and a quality's, for a cycle trace (§10).
    ///
    /// # Errors
    ///
    /// The error of a global the program does not take the value into.
    pub fn apply_inputs(
        &mut self,
        variables: &mut dyn CompiledVariables,
        mut changed: Option<&mut Vec<SmolStr>>,
    ) -> Result<(), RuntimeError> {
        let now = Instant::now();
        let taken: Vec<(Option<Value>, Quality)> = {
            let state = self.shared.lock();
            state
                .points
                .iter()
                .enumerate()
                .map(|(index, point)| {
                    let value = if point.access.reads() && point.pending.is_none() {
                        point.value.clone()
                    } else {
                        None
                    };
                    (value, self.shared.quality(&state, index, now))
                })
                .collect()
        };
        for (slot, (value, quality)) in self.points.iter_mut().zip(taken) {
            if let Some(value) = value {
                let held = changed
                    .is_some()
                    .then(|| variables.read(&slot.global))
                    .transpose()?;
                variables.write(&slot.global, value.clone())?;
                if let (Some(changed), Some(held)) = (changed.as_deref_mut(), held)
                    && held != value
                {
                    changed.push(slot.global.0.clone());
                }
                slot.baseline = Some(value);
            }
            if let Some(target) = &mut slot.quality
                && target.written != Some(quality)
            {
                let type_name = match &target.type_name {
                    Some(name) => name.clone(),
                    None => match variables.read(&target.global)? {
                        Value::Enum(value) => value.type_name().clone(),
                        _ => continue,
                    },
                };
                let held = changed
                    .is_some()
                    .then(|| variables.read(&target.global))
                    .transpose()?;
                let value = Value::Enum(Box::new(EnumValue::from_canonical_parts(
                    type_name.clone(),
                    SmolStr::new(quality.name()),
                    quality.value(),
                )));
                variables.write(&target.global, value.clone())?;
                if let (Some(changed), Some(held)) = (changed.as_deref_mut(), held)
                    && held != value
                {
                    changed.push(target.global.0.clone());
                }
                target.type_name = Some(type_name);
                target.written = Some(quality);
            }
        }
        Ok(())
    }

    /// Takes the value of each writing point's global for the worker, after the program ran and
    /// before the outputs are written (§5 item 4): a value that changed since the runtime last
    /// took it waits to be written, the newest winning, and a `write` point's value once after
    /// each connection. A `REAL` or `LREAL` that is not finite is not written: the point is in
    /// `Error` until a finite value is.
    ///
    /// # Errors
    ///
    /// The error of a global the program cannot read.
    pub fn capture_outputs(
        &mut self,
        variables: &mut dyn CompiledVariables,
    ) -> Result<(), RuntimeError> {
        let mut current = Vec::new();
        for (index, slot) in self.points.iter().enumerate() {
            if slot.access.writes() {
                current.push((index, variables.read(&slot.global)?));
            }
        }
        let mut state = self.shared.lock();
        for (index, value) in current {
            let slot = &mut self.points[index];
            if slot.float && !is_finite(&value) {
                let var = state.points[index].var.clone();
                let failure =
                    Failure::new(Cause::BadInput, &format!("{var} is not a finite number"));
                state.set_value_error(index, Some(failure));
                continue;
            }
            if state.points[index].value_error.is_some() {
                state.set_value_error(index, None);
            }
            // A `read_write` point's first value is the program's initial one, which the
            // controller's value replaces: it is no change for the controller.
            if slot.baseline.is_none() && slot.access == Access::ReadWrite {
                slot.baseline = Some(value);
                continue;
            }
            let point = &mut state.points[index];
            if slot.baseline.as_ref() != Some(&value) || point.resend {
                point.pending = Some(value.clone());
                point.resend = false;
                slot.baseline = Some(value);
            }
        }
        Ok(())
    }

    /// What the connection's link recorded since the last call, oldest first, for the event
    /// store (§8 item 2).
    #[must_use]
    pub fn take_records(&self) -> Vec<EnipRecord> {
        self.shared.lock().take_records()
    }

    /// The configuration that this connection runs with.
    pub(crate) fn config(&self) -> &EnipConnection {
        &self.shared.config
    }

    /// Each point's variable with its quality now, and why the controller refused it (§5 item 5).
    pub(crate) fn points(&self) -> Vec<(String, Quality, Option<String>)> {
        let now = Instant::now();
        let state = self.shared.lock();
        state
            .points
            .iter()
            .enumerate()
            .map(|(index, point)| {
                let quality = self.shared.quality(&state, index, now);
                let failure = point.error.as_ref().or(point.value_error.as_ref());
                (
                    point.var.clone(),
                    quality,
                    failure
                        .filter(|_| quality == Quality::Error)
                        .map(|failure| failure.text().to_string()),
                )
            })
            .collect()
    }

    /// The connection's link as it stands now (§9).
    #[must_use]
    pub fn link(&self) -> Link {
        let now = Instant::now();
        let state = self.shared.lock();
        let config = &self.shared.config;
        let place = format!("{}:{} slot {}", config.host, config.port, config.slot);
        let in_error: Vec<&str> = state
            .points
            .iter()
            .enumerate()
            .filter(|(index, _)| self.shared.quality(&state, *index, now) == Quality::Error)
            .map(|(_, point)| point.var.as_str())
            .collect();
        let standing = match state.phase {
            Phase::Connecting => Standing::Connecting,
            Phase::Connected if in_error.is_empty() => Standing::Connected,
            Phase::Connected => Standing::Degraded,
            Phase::Failed => Standing::Failed,
        };
        let points = state.points.len();
        let detail = match standing {
            Standing::Connecting => place,
            Standing::Connected => format!(
                "{place}, {points} points, cycle {} ms",
                config.cycle.as_millis()
            ),
            Standing::Degraded => format!(
                "{place}, {points} points, {} in error: {}",
                in_error.len(),
                in_error.join(", ")
            ),
            Standing::Failed => {
                let attempts = if state.attempts > 0 {
                    format!(", attempt {}", state.attempts)
                } else {
                    String::new()
                };
                let next = match state.next_attempt {
                    Some(at) if at > now => {
                        let ms = u64::try_from((at - now).as_millis()).unwrap_or(u64::MAX);
                        format!(
                            ", next in {}",
                            time_words(ms.div_ceil(1_000).saturating_mul(1_000))
                        )
                    }
                    _ => String::from(", trying again"),
                };
                format!("{place}{attempts}{next}")
            }
        };
        let (last_error, cause) = match (&state.failure, in_error.first()) {
            (Some(failure), _) if standing == Standing::Failed => {
                (failure.text().to_string(), failure.cause())
            }
            (_, Some(_)) => state
                .points
                .iter()
                .find_map(|point| point.error.as_ref().or(point.value_error.as_ref()))
                .map_or((String::new(), Cause::None), |failure| {
                    (failure.text().to_string(), failure.cause())
                }),
            _ => (String::new(), Cause::None),
        };
        Link {
            name: format!("enip:{}", config.name),
            standing,
            last_error,
            cause,
            detail,
        }
    }
}

/// `ms` in its two largest units of `d`, `h`, `min` and `s`, rounded down, without the smaller of
/// the two when that is 0: `0 s`, `45 s`, `12 min 5 s`, `2 h 13 min`, `3 d` (specification 49 §9).
fn time_words(ms: u64) -> String {
    const UNITS: [(u64, &str); 4] = [
        (86_400_000, "d"),
        (3_600_000, "h"),
        (60_000, "min"),
        (1_000, "s"),
    ];
    let mut units = UNITS.iter().skip_while(|(unit, _)| ms < *unit);
    let Some(&(unit, name)) = units.next() else {
        return String::from("0 s");
    };
    let rest = ms % unit;
    match units.next() {
        Some(&(smaller, smaller_name)) if rest >= smaller => {
            format!("{} {name} {} {smaller_name}", ms / unit, rest / smaller)
        }
        _ => format!("{} {name}", ms / unit),
    }
}
