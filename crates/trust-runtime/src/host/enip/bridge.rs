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
use crate::runtime::{write_noted, BoundGlobal, GlobalPort, NamedVariable, ProgramNames};
use crate::value::{EnumValue, Value};

/// The name of the enumeration of a point's quality (§5 item 3), without its namespace.
const QUALITY_TYPE: &str = "PointQuality";

/// Two declarations can use the same Logix type even when their names or subranges differ.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Declaration {
    name: SmolStr,
    shape: TypeShape,
    bounds: Option<(i64, i64)>,
}

/// A point's globals and how its value lies over the tag's bytes.
#[derive(Debug, Clone)]
pub struct Binding {
    global: BoundGlobal,
    declaration: Declaration,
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
    pub(super) fn of(global: &str, quality: Option<&str>, shape: &TypeShape) -> Self {
        let layout = Layout::of(shape).expect("a type a point takes");
        Self {
            global: BoundGlobal(SmolStr::new(global)),
            declaration: Declaration {
                name: layout.declared().into(),
                shape: shape.clone(),
                bounds: None,
            },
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
    program: &ProgramNames<'_>,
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
            let filled = |global: &NamedVariable| {
                let taken = global.check_filled();
                taken.map_err(|why| format!("point '{}': {why}", point.var))
            };
            if point.access.reads() {
                filled(&global)?;
            }
            let quality_name = format!("{}_quality", point.var);
            let quality = match program.global(&quality_name) {
                Some(quality) if is_point_quality(&quality.shape) => {
                    filled(&quality)?;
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
                declaration: Declaration {
                    name: global.type_name.to_ascii_uppercase().into(),
                    shape: global.shape,
                    bounds: global.bounds,
                },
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
    declaration: Declaration,
    access: Access,
    /// How the global lies over the tag's bytes, by which the worker exchanges it from the start.
    layout: Layout,
    /// The value that the global held when the runtime last put into it or took from it: a
    /// change from it is the program's (§5 item 4).
    baseline: Option<Value>,
    quality: Option<QualitySlot>,
}

impl Slot {
    /// Whether the global, which holds `held` before the controller's value goes there, was changed
    /// since the runtime last saw it, by a tool or the HMI: the change goes out after the scan
    /// (specification 11, "Points that are read and written" item 2). What it holds at the first look
    /// is the start's value, which is no change.
    fn was_changed(&mut self, held: Value) -> bool {
        match &self.baseline {
            Some(seen) => *seen != held && (!self.layout.is_float() || is_finite(&held)),
            None => {
                self.baseline = Some(held);
                false
            }
        }
    }
}

/// A point's `<var>_quality` global.
#[derive(Debug)]
struct QualitySlot {
    global: BoundGlobal,
    /// The name of the enumeration the global is of, which a written value names; known at the
    /// first write, from the value the global holds.
    type_name: Option<SmolStr>,
}

impl QualitySlot {
    /// The slot of `global`, into which nothing is written yet.
    fn new(global: BoundGlobal) -> Self {
        Self {
            global,
            type_name: None,
        }
    }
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
                declaration: binding.declaration,
                access: point.access,
                layout: binding.layout,
                baseline: None,
                quality: binding.quality.map(QualitySlot::new),
            })
            .collect();
        Self { shared, points }
    }

    /// The bindings of the connection's points to `changed`, the program of an online change
    /// (specification 11 §6.7.1).
    ///
    /// # Errors
    ///
    /// As [`resolve`], and a point whose global lies otherwise over the tag's bytes than at the
    /// connection's start, by which its worker exchanges them.
    pub(crate) fn bindings_in(&self, changed: &ProgramNames<'_>) -> Result<Vec<Binding>, String> {
        let points = &self.shared.config.points;
        let bindings = resolve(changed, points)?;
        for ((point, slot), binding) in points.iter().zip(&self.points).zip(&bindings) {
            if slot.layout != binding.layout {
                return Err(format!(
                    "point '{}': the type of '{}' changes the layout of its tag, which the \
                     connection takes at its start: restart the runtime with the changed program",
                    point.var,
                    binding.global.name()
                ));
            }
        }
        Ok(bindings)
    }

    /// The variables of the points that [`Self::bindings_in`] refuses, each point bound alone.
    pub(crate) fn unfit_in(&self, changed: &ProgramNames<'_>) -> Vec<SmolStr> {
        let points = self.shared.config.points.iter().zip(&self.points);
        points
            .filter(|(point, slot)| {
                let bound = resolve(changed, std::slice::from_ref(point));
                bound.map_or(true, |bound| {
                    bound.iter().any(|binding| binding.layout != slot.layout)
                })
            })
            .map(|(point, _)| SmolStr::new(&point.var))
            .collect()
    }

    /// Keep a point's changes only while its global keeps its declared type (specification 11,
    /// "Points that are read and written" item 4). The worker still uses the same tag layout.
    pub(crate) fn rebind(&mut self, bindings: Vec<Binding>) {
        let mut state = self.shared.lock();
        let slots = self.points.iter_mut().zip(bindings);
        for ((slot, binding), point) in slots.zip(&mut state.points) {
            if slot.declaration != binding.declaration {
                slot.declaration = binding.declaration;
                slot.baseline = None;
                point.cancel_write();
                point.value = None;
                point.updated = None;
            }
            slot.global = binding.global;
            slot.quality = binding.quality.map(QualitySlot::new);
        }
    }

    /// Drop waiting changes and note the starting values before a tool can write in the first scan.
    pub(crate) fn program_started(&mut self, port: &mut (impl GlobalPort + ?Sized)) {
        let mut state = self.shared.lock();
        for (slot, point) in self.points.iter_mut().zip(&mut state.points) {
            if slot.access.writes() {
                slot.baseline = None;
                point.cancel_write();
            }
        }
        drop(state);
        self.program_changed(port);
    }

    /// The program stopped or faulted: a controller that connects from now on gets nothing before the next
    /// scan (§5 item 4).
    pub(crate) fn program_stopped(&self) {
        self.shared.lock().standstill.begins();
    }

    /// After an online change only the shared globals whose type changed begin anew.
    pub(crate) fn program_changed(&mut self, port: &mut (impl GlobalPort + ?Sized)) {
        for slot in &mut self.points {
            if slot.access == Access::ReadWrite && slot.baseline.is_none() {
                slot.baseline = port.read(&slot.global).ok();
            }
        }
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

    /// Only a `Good` reading can replace the global's value (§5 items 4 and 5). A `read_write`
    /// point also leaves a waiting command or a tool's change alone. The quality reaches its
    /// `_quality` global in every case.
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
                    let quality = self.shared.quality(&state, index, now);
                    let value = if quality == Quality::Good
                        && point.access.reads()
                        && point.pending.is_none()
                    {
                        point.value.clone()
                    } else {
                        None
                    };
                    (value, quality)
                })
                .collect()
        };
        for (slot, (value, quality)) in self.points.iter_mut().zip(taken) {
            let from_a_tool =
                slot.access == Access::ReadWrite && slot.was_changed(variables.read(&slot.global)?);
            if let Some(value) = value.filter(|_| !from_a_tool) {
                write_noted(variables, &slot.global, &value, changed.as_deref_mut())?;
                if slot.access == Access::ReadWrite {
                    // A STRING may have room for only part of the controller's text.
                    slot.baseline = Some(variables.read(&slot.global)?);
                }
            }
            // Before every scan, since a restart or a tool may have changed the global.
            if let Some(target) = &mut slot.quality {
                let type_name = match &target.type_name {
                    Some(name) => name.clone(),
                    None => match variables.read(&target.global)? {
                        Value::Enum(value) => value.type_name().clone(),
                        _ => continue,
                    },
                };
                let value = Value::Enum(Box::new(EnumValue::from_canonical_parts(
                    type_name.clone(),
                    SmolStr::new(quality.name()),
                    quality.value(),
                )));
                write_noted(variables, &target.global, &value, changed.as_deref_mut())?;
                target.type_name = Some(type_name);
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
            if slot.layout.is_float() && !is_finite(&value) {
                // This replaces the last command too. A return to that number is a new change.
                state.points[index].cancel_write();
                slot.baseline = Some(value);
                let var = state.points[index].var.clone();
                let failure =
                    Failure::new(Cause::BadInput, &format!("{var} is not a finite number"));
                state.set_value_error(index, Some(failure));
                continue;
            }
            // A `read_write` point's first value is the program's initial one, which the
            // controller's value replaces: it is no change for the controller.
            if slot.baseline.is_none() && slot.access == Access::ReadWrite {
                slot.baseline = Some(value);
                continue;
            }
            if slot.baseline.as_ref() != Some(&value) {
                state.points[index].pending = Some(value.clone());
                slot.baseline = Some(value);
            }
        }
        state.standstill.ends();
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
                .find_map(|point| point.value_error.as_ref().or(point.error.as_ref()))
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

#[cfg(test)]
mod tests;
