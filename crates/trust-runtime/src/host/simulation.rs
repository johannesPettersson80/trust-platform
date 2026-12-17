//! Simulation configuration and scheduler hooks.

#![allow(missing_docs)]

use std::collections::VecDeque;
use std::num::IntErrorKind;
use std::path::Path;

use rapier3d::dynamics::{RevoluteJoint, RevoluteJointBuilder};
use rapier3d::math::{rotation_from_angle, AngVector, Vector};
use sha2::{Digest, Sha256};
use smol_str::SmolStr;

use crate::error::RuntimeError;
use crate::io::{IoAddress, IoSize};
use crate::value::{Duration, Value};
use crate::CompiledRuntime;

#[path = "simulation/file.rs"]
mod file;
#[path = "simulation/plant.rs"]
mod plant;
/// The speed words and the target kind of a status answer (specification 35, A2.4 and B9.2).
#[path = "simulation/speed.rs"]
pub mod speed;
#[path = "simulation/values.rs"]
mod values;
pub(crate) use file::read_simulation_toml;
pub use file::simulation_toml_schema;
use plant::PlantSystem;
pub(crate) use plant::SUPPORTED_MODEL_KINDS;
pub use plant::{
    is_plant_controller, plant_converts, plant_name, PlantConfig, PlantName, PlantSystemConfig,
    PLANT_CONTROLLER_MEMBERS,
};

const MAX_DURATION_MILLIS: u64 = (i64::MAX / 1_000_000) as u64;

/// A signal of the program that the simulation writes before a scan or reads after one
/// (specification 46 §2): a process-image address, or a variable by its path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProgramSignal {
    Address(IoAddress),
    Variable(String),
}

/// The program's signals that a simulation reaches ([`SimulationConfig::program_signals`]), each
/// once: the plants' (in the order of their ids), then the couplings', the disturbances' and the
/// physics' signals.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ProgramSignals {
    /// Written before a scan: the plants' feedback, the measurements a Control.PID holds, the
    /// couplings' and the disturbances' targets, and the physics' encoders.
    pub written: Vec<ProgramSignal>,
    /// Read after a scan: the plants' commands, the couplings' sources and the physics' enable
    /// inputs.
    pub read: Vec<ProgramSignal>,
}

#[derive(Debug, Clone)]
pub struct SimulationConfig {
    pub enabled: bool,
    pub seed: u64,
    pub time_scale: u32,
    pub couplings: Vec<SignalCouplingRule>,
    pub disturbances: Vec<SimulationDisturbance>,
    pub physics: Option<PhysicsConfig>,
    pub plant_system: PlantSystemConfig,
}

impl Default for SimulationConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            seed: 0,
            time_scale: 1,
            couplings: Vec::new(),
            disturbances: Vec::new(),
            physics: None,
            plant_system: PlantSystemConfig::default(),
        }
    }
}

impl SimulationConfig {
    /// The program's signals this simulation reaches, so that a runner which steps the program
    /// elsewhere, on a device, writes the simulation's values into each step and reads its inputs
    /// back from the step's reply (specification 22, "A plant in the loop"): a plant's `pid:`
    /// target as the Control.PID members that hold the measurement.
    #[must_use]
    pub fn program_signals(&self) -> ProgramSignals {
        let mut signals = ProgramSignals::default();
        self.plant_system.program_signals(&mut signals);
        for coupling in &self.couplings {
            signals
                .read
                .push(ProgramSignal::Address(coupling.source.clone()));
            signals
                .written
                .push(ProgramSignal::Address(coupling.target.clone()));
        }
        for disturbance in &self.disturbances {
            if let SimulationDisturbanceKind::SetInput { target, .. } = &disturbance.kind {
                signals.written.push(ProgramSignal::Address(target.clone()));
            }
        }
        if let Some(physics) = self.physics.as_ref().filter(|physics| physics.enabled) {
            for joint in &physics.joints {
                signals
                    .read
                    .push(ProgramSignal::Address(joint.enable_source.clone()));
                signals
                    .written
                    .push(ProgramSignal::Address(joint.feedback_target.clone()));
            }
        }
        for list in [&mut signals.written, &mut signals.read] {
            let mut seen = Vec::new();
            list.retain(|signal| {
                let fresh = !seen.contains(signal);
                if fresh {
                    seen.push(signal.clone());
                }
                fresh
            });
        }
        signals
    }

    pub(crate) fn from_toml_text(text: &str, source: &str) -> Result<Self, RuntimeError> {
        file::read(text, source)
    }

    pub fn load(path: impl AsRef<Path>) -> Result<Self, RuntimeError> {
        let path = path.as_ref();
        let text = std::fs::read_to_string(path).map_err(|err| {
            RuntimeError::InvalidConfig(
                format!(
                    "{}: failed to read simulation config: {err}",
                    path.display()
                )
                .into(),
            )
        })?;
        Self::from_toml_text(&text, &path.display().to_string())
    }

    pub fn load_optional(path: impl AsRef<Path>) -> Result<Option<Self>, RuntimeError> {
        let path = path.as_ref();
        if !path.is_file() {
            return Ok(None);
        }
        Self::load(path).map(Some)
    }
}

#[derive(Debug, Clone)]
pub struct SignalCouplingRule {
    pub source: IoAddress,
    pub target: IoAddress,
    pub threshold: Option<f64>,
    pub delay: Duration,
    pub on_true: Option<Value>,
    pub on_false: Option<Value>,
}

#[derive(Debug, Clone)]
pub struct SimulationDisturbance {
    pub at: Duration,
    pub kind: SimulationDisturbanceKind,
}

#[derive(Debug, Clone)]
pub struct PhysicsConfig {
    pub enabled: bool,
    pub backend: PhysicsBackend,
    pub step: Duration,
    pub encoder_counts_per_radian: f64,
    pub joints: Vec<PhysicsJointConfig>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PhysicsBackend {
    InTreeRapier,
}

#[derive(Debug, Clone)]
pub struct PhysicsJointConfig {
    pub id: SmolStr,
    pub kind: PhysicsJointKind,
    pub enable_source: IoAddress,
    pub feedback_target: IoAddress,
    pub velocity_rad_per_s: f64,
    pub lower_rad: f64,
    pub upper_rad: f64,
    pub encoder_counts_per_radian: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PhysicsJointKind {
    Revolute,
}

#[derive(Debug, Clone)]
pub enum SimulationDisturbanceKind {
    SetInput { target: IoAddress, value: Value },
    Fault { message: SmolStr },
}

#[derive(Debug, Clone)]
struct PendingEffect {
    due: Duration,
    sequence: u64,
    target: IoAddress,
    value: Value,
}

#[derive(Debug, Clone)]
pub struct SimulationController {
    config: SimulationConfig,
    disturbances: Vec<SimulationDisturbance>,
    disturbance_cursor: usize,
    pending_effects: VecDeque<PendingEffect>,
    next_sequence: u64,
    last_coupling_values: Vec<Option<Value>>,
    physics: Option<PhysicsController>,
    plants: PlantSystem,
    configuration_digest: String,
    active_configuration_revision: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SimulationStatus {
    pub active: bool,
    pub time_scale: u32,
    pub effective_seed: u64,
    pub random_algorithm: &'static str,
    pub random_algorithm_version: u32,
    pub restart_policy: &'static str,
    pub plants: Vec<PlantStatus>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PlantStatus {
    pub id: String,
    pub model: String,
    pub enabled: bool,
    pub step: Duration,
    pub simulated_time: Duration,
    pub state: Vec<f64>,
    pub transformed_command: Vec<f64>,
    pub applied_input: Vec<f64>,
    pub ideal_output: Vec<f64>,
    pub measured_feedback: Vec<f64>,
    pub published_feedback: Vec<f64>,
    pub actuators: Vec<ActuatorStatus>,
    pub active_uncertainties: Vec<String>,
    pub active_dropouts: Vec<String>,
    pub pending_events: usize,
    pub delay_buffer_depth: usize,
    pub accumulated_remainder: Duration,
    pub last_substeps: usize,
    pub last_fault: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ActuatorStatus {
    pub position: f64,
    pub applied: f64,
    pub saturation_active: bool,
    pub slew_limit_active: bool,
    pub deadband_active: bool,
    pub stiction_active: bool,
    pub stuck: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SimulationTraceSnapshot {
    pub effective_seed: u64,
    pub random_algorithm: &'static str,
    pub random_algorithm_version: u32,
    pub runtime_version: &'static str,
    pub restart_policy: &'static str,
    pub configuration_digest: String,
    pub capacity_per_plant: usize,
    pub dropped_rows: u64,
    pub plant_stats: Vec<PlantTraceStats>,
    pub rows: Vec<SimulationTraceRow>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlantTraceStats {
    pub plant_id: String,
    pub retained_rows: usize,
    pub dropped_rows: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlantTraceClearResult {
    pub plant_id: String,
    pub prior_row_count: usize,
    pub prior_dropped_row_count: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlantTraceClearError {
    StatusUnavailable,
    RevisionConflict,
    PlantNotFound,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SimulationRuntimeSnapshot {
    /// Native host qualification; absent on model-only snapshots.
    pub simulation_only_io: Option<bool>,
    pub active_configuration_revision: Option<String>,
    pub status: SimulationStatus,
    pub trace: SimulationTraceSnapshot,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SimulationTraceRow {
    pub sequence: u64,
    pub plant_id: String,
    pub model: String,
    pub simulation_time: Duration,
    pub state: Vec<f64>,
    pub transformed_command: Vec<f64>,
    pub applied_input: Vec<f64>,
    pub ideal_output: Vec<f64>,
    pub measured_feedback: Vec<f64>,
    pub queued_feedback: Vec<f64>,
    pub fired_events: Vec<&'static str>,
}

impl SimulationController {
    pub fn new(config: SimulationConfig) -> Self {
        let configuration_digest = simulation_config_digest(&config);
        let last_coupling_values = vec![None; config.couplings.len()];
        let physics = config
            .physics
            .as_ref()
            .filter(|physics| physics.enabled && !physics.joints.is_empty())
            .map(|physics| {
                PhysicsController::new(physics, config.plant_system.max_substeps_per_cycle)
            });
        let plants = PlantSystem::new(&config.plant_system);
        Self {
            disturbances: config.disturbances.clone(),
            config,
            disturbance_cursor: 0,
            pending_effects: VecDeque::new(),
            next_sequence: 0,
            last_coupling_values,
            physics,
            plants,
            configuration_digest,
            active_configuration_revision: None,
        }
    }

    #[must_use]
    pub fn with_active_configuration_revision(mut self, revision: String) -> Self {
        self.active_configuration_revision = Some(revision);
        self
    }

    /// The controller as a restart of the program leaves it (specification 46 §5.3): every plant
    /// recreated from its configuration, the plant-local random streams, the disturbances, the
    /// couplings and the pending effects back at their start, and the same configuration revision,
    /// so that a cold and a warm restart do not carry plant state across. The plants start at
    /// `origin`, the process time the restarted runtime continues from (§6.1 item 4), so that its
    /// first cycle finds them in their initial state and they integrate no time from before the
    /// restart: a restart and a fresh start give the same trace. The physics joints start at angle
    /// zero and at `origin` too (specification 11 §6.9.4).
    #[must_use]
    pub fn recreated_at(&self, origin: Duration) -> Self {
        let mut fresh = Self::new(self.config.clone());
        fresh.plants.start_at(origin);
        if let Some(physics) = fresh.physics.as_mut() {
            physics.start_at(origin);
        }
        match &self.active_configuration_revision {
            Some(revision) => fresh.with_active_configuration_revision(revision.clone()),
            None => fresh,
        }
    }

    /// The snapshot that the scheduler's `SimulationSnapshot` command answers with: the plants'
    /// status and trace, and whether all of `runtime`'s attached I/O is simulated (specification
    /// 35, A2.4), which an isolated run of Control Studio requires (A2.6).
    #[must_use]
    pub fn runtime_snapshot_for(&self, runtime: &CompiledRuntime) -> SimulationRuntimeSnapshot {
        let mut snapshot = self.runtime_snapshot();
        snapshot.simulation_only_io = Some(runtime.simulation_only_io());
        snapshot
    }

    #[must_use]
    pub fn runtime_snapshot(&self) -> SimulationRuntimeSnapshot {
        SimulationRuntimeSnapshot {
            simulation_only_io: None,
            active_configuration_revision: self.active_configuration_revision.clone(),
            status: self.status(),
            trace: self.trace_snapshot(),
        }
    }

    #[must_use]
    pub fn status(&self) -> SimulationStatus {
        SimulationStatus {
            active: self.enabled(),
            time_scale: self.time_scale(),
            effective_seed: self.config.seed,
            random_algorithm: "splitmix64",
            random_algorithm_version: 1,
            restart_policy: "reset_on_cold_and_warm_restart",
            plants: self.plants.statuses(),
        }
    }

    #[must_use]
    pub fn trace_snapshot(&self) -> SimulationTraceSnapshot {
        SimulationTraceSnapshot {
            effective_seed: self.config.seed,
            random_algorithm: "splitmix64",
            random_algorithm_version: 1,
            runtime_version: env!("CARGO_PKG_VERSION"),
            restart_policy: "reset_on_cold_and_warm_restart",
            configuration_digest: self.configuration_digest.clone(),
            capacity_per_plant: self.config.plant_system.trace_capacity(),
            dropped_rows: self.plants.dropped_trace_rows(),
            plant_stats: self.plants.trace_stats(),
            rows: self.plants.trace_rows(),
        }
    }

    pub fn clear_trace(&mut self) {
        self.plants.clear_trace();
    }

    /// Clears one plant's trace for the scheduler's `SimulationTraceClear` command (specification
    /// 47, `plant.trace.clear`): refused when the active configuration is not the revision the
    /// request read, or when no plant has the ID.
    pub fn clear_plant_trace(
        &mut self,
        plant_id: &str,
        expected_active_revision: &str,
    ) -> Result<PlantTraceClearResult, PlantTraceClearError> {
        if self.active_configuration_revision.as_deref() != Some(expected_active_revision) {
            return Err(PlantTraceClearError::RevisionConflict);
        }
        self.plants
            .clear_plant_trace(plant_id)
            .ok_or(PlantTraceClearError::PlantNotFound)
    }

    #[must_use]
    pub fn enabled(&self) -> bool {
        self.config.enabled
    }

    #[must_use]
    pub fn time_scale(&self) -> u32 {
        self.config.time_scale.max(1)
    }

    /// The simulation's work before a scan at simulation time `now`, on the scan thread
    /// (specification 46, §2 step 1 and §13.2): the scripted disturbances and the delayed coupling and
    /// physics effects that are due are written to the input image, and each plant publishes its
    /// completed feedback to its feedback targets, so that the scan reads them.
    ///
    /// # Errors
    ///
    /// The simulation fault of a disturbance, an effect or a plant whose feedback cannot be written,
    /// which latches the runtime's fault through its fault policy for a disturbance or an effect.
    pub fn apply_pre_cycle(
        &mut self,
        now: Duration,
        runtime: &mut CompiledRuntime,
    ) -> Result<(), RuntimeError> {
        if !self.enabled() {
            return Ok(());
        }

        while self.disturbance_cursor < self.disturbances.len() {
            let disturbance = &self.disturbances[self.disturbance_cursor];
            if disturbance.at.as_nanos() > now.as_nanos() {
                break;
            }
            self.disturbance_cursor += 1;
            match &disturbance.kind {
                SimulationDisturbanceKind::SetInput { target, value } => {
                    if let Err(err) = runtime.write_io(target, value.clone()) {
                        let msg = format!("simulation disturbance failed for {target}: {err}");
                        return Err(runtime.simulation_fault(msg));
                    }
                }
                SimulationDisturbanceKind::Fault { message } => {
                    return Err(runtime.simulation_fault(message.clone()));
                }
            }
        }

        while let Some(effect) = self.pending_effects.front() {
            if effect.due.as_nanos() > now.as_nanos() {
                break;
            }
            let effect = self
                .pending_effects
                .pop_front()
                .expect("front element must exist");
            if let Err(err) = runtime.write_io(&effect.target, effect.value.clone()) {
                let msg = format!(
                    "simulation delayed effect failed for {}: {err}",
                    effect.target
                );
                return Err(runtime.simulation_fault(msg));
            }
        }

        self.plants.publish(runtime)?;

        Ok(())
    }

    /// The simulation's work after a scan that ended at simulation time `now` (specification 46,
    /// §2 steps 3 to 5, §6.2): the couplings and physics joints read the outputs the scan
    /// committed and queue their effects, and each plant reads its command sources from the program
    /// as the scan left it and advances through the elapsed time; nothing is written to the program,
    /// and the new feedback waits for the next [`Self::apply_pre_cycle`].
    ///
    /// # Errors
    ///
    /// The simulation fault of a source that cannot be read or a plant that cannot advance.
    pub fn apply_post_cycle(
        &mut self,
        now: Duration,
        runtime: &CompiledRuntime,
    ) -> Result<(), RuntimeError> {
        if !self.enabled() {
            return Ok(());
        }

        for idx in 0..self.config.couplings.len() {
            let coupling = self.config.couplings[idx].clone();
            let source_value = runtime.read_io(&coupling.source)?;
            let next_value = derive_coupling_value(&coupling, &source_value)?;
            if self.last_coupling_values[idx].as_ref() == Some(&next_value) {
                continue;
            }
            self.last_coupling_values[idx] = Some(next_value.clone());
            let due =
                Duration::from_nanos(now.as_nanos().saturating_add(coupling.delay.as_nanos()));
            self.enqueue_effect(PendingEffect {
                due,
                sequence: self.next_sequence,
                target: coupling.target.clone(),
                value: next_value,
            });
            self.next_sequence = self.next_sequence.saturating_add(1);
        }
        if let Some(physics) = self.physics.as_mut() {
            let effects = physics.step(now, runtime)?;
            for effect in effects {
                self.enqueue_effect(PendingEffect {
                    due: now,
                    sequence: self.next_sequence,
                    target: effect.target,
                    value: effect.value,
                });
                self.next_sequence = self.next_sequence.saturating_add(1);
            }
        }
        self.plants.advance(now, runtime)?;
        Ok(())
    }

    fn enqueue_effect(&mut self, effect: PendingEffect) {
        self.pending_effects.push_back(effect);
        let mut effects = self.pending_effects.drain(..).collect::<Vec<_>>();
        effects.sort_by_key(|item| (item.due.as_nanos(), item.sequence));
        self.pending_effects = effects.into_iter().collect();
    }
}

pub fn file_content_revision(path: impl AsRef<Path>) -> Result<String, RuntimeError> {
    let bytes = match std::fs::read(path.as_ref()) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Vec::new(),
        Err(error) => {
            return Err(RuntimeError::InvalidConfig(
                format!("{}: {error}", path.as_ref().display()).into(),
            ));
        }
    };
    Ok(format!("sha256:{}", hex::encode(Sha256::digest(bytes))))
}

/// The physics joints, which advance with simulation time in whole fixed steps, as the plants do
/// (specification 11 §6.9.4; specification 46 §6.2, §6.3).
#[derive(Debug, Clone)]
struct PhysicsController {
    step: Duration,
    /// The most steps that the time after one cycle may require: the simulation's
    /// `max_plant_substeps_per_cycle`.
    max_steps_per_cycle: usize,
    /// The simulation time of the last post-cycle boundary, from which the next one's elapsed time
    /// counts.
    last_time: Duration,
    /// The elapsed simulation time, in nanoseconds, that no whole step has taken yet.
    accumulator_nanos: i64,
    joints: Vec<PhysicsJointState>,
}

#[derive(Debug, Clone)]
struct PhysicsJointState {
    config: PhysicsJointConfig,
    angle_rad: f64,
    rapier_joint: RevoluteJoint,
}

#[derive(Debug, Clone)]
struct PhysicsEffect {
    target: IoAddress,
    value: Value,
}

impl PhysicsController {
    fn new(config: &PhysicsConfig, max_steps_per_cycle: usize) -> Self {
        match config.backend {
            PhysicsBackend::InTreeRapier => {}
        }
        let joints = config
            .joints
            .iter()
            .cloned()
            .map(PhysicsJointState::new)
            .collect();
        Self {
            step: config.step,
            max_steps_per_cycle,
            last_time: Duration::ZERO,
            accumulator_nanos: 0,
            joints,
        }
    }

    /// Starts physics' time at `origin`, the process time a restarted runtime continues from, so
    /// that its next advance takes only the time after it.
    fn start_at(&mut self, origin: Duration) {
        self.last_time = origin;
    }

    /// Advances through the simulation time from the last post-cycle boundary to `now`: one fixed
    /// step for each whole step that the elapsed time and the remainder kept from earlier cycles
    /// hold, each enabled joint turning in every step as its enable source reads after the cycle.
    /// Gives the encoder of each enabled joint.
    fn step(
        &mut self,
        now: Duration,
        runtime: &CompiledRuntime,
    ) -> Result<Vec<PhysicsEffect>, RuntimeError> {
        let elapsed = now.as_nanos().saturating_sub(self.last_time.as_nanos());
        self.last_time = now;
        self.accumulator_nanos = self.accumulator_nanos.saturating_add(elapsed.max(0));
        let step_nanos = self.step.as_nanos();
        let steps = self.accumulator_nanos.checked_div(step_nanos).unwrap_or(0);
        if !usize::try_from(steps).is_ok_and(|steps| steps <= self.max_steps_per_cycle) {
            return Err(simulation_fault("physics exceeded substep limit"));
        }
        self.accumulator_nanos -= steps * step_nanos;
        let dt_s = step_nanos as f64 / 1_000_000_000.0;
        let mut effects = Vec::new();
        for joint in &mut self.joints {
            if !joint.enabled(runtime)? {
                continue;
            }
            for _ in 0..steps {
                joint.turn(dt_s);
            }
            effects.push(PhysicsEffect {
                target: joint.config.feedback_target.clone(),
                value: Value::Word(joint.encoder()),
            });
        }
        Ok(effects)
    }
}

impl PhysicsJointState {
    fn new(config: PhysicsJointConfig) -> Self {
        let rapier_joint = match config.kind {
            PhysicsJointKind::Revolute => RevoluteJointBuilder::new(Vector::Y)
                .limits([config.lower_rad as f32, config.upper_rad as f32])
                .build(),
        };
        Self {
            config,
            angle_rad: 0.0,
            rapier_joint,
        }
    }

    fn enabled(&self, runtime: &CompiledRuntime) -> Result<bool, RuntimeError> {
        runtime
            .read_io(&self.config.enable_source)
            .map(|value| value_to_bool(&value))
            .map_err(|err| {
                simulation_fault(format!(
                    "physics enable read failed for {}: {err}",
                    self.config.enable_source
                ))
            })
    }

    /// One fixed step of `dt_s` seconds: the angle turns by the joint's velocity and stays within its
    /// limits.
    fn turn(&mut self, dt_s: f64) {
        self.angle_rad = (self.angle_rad + self.config.velocity_rad_per_s * dt_s)
            .clamp(self.config.lower_rad, self.config.upper_rad);
    }

    /// The encoder counts of the joint's angle, bounded to a `WORD`.
    fn encoder(&self) -> u16 {
        let base = rotation_from_angle(AngVector::new(0.0, 0.0, 0.0));
        let rotated = rotation_from_angle(AngVector::new(0.0, self.angle_rad as f32, 0.0));
        let measured_rad = f64::from(self.rapier_joint.angle(&base, &rotated));
        let counts = (measured_rad * self.config.encoder_counts_per_radian).round();
        counts.clamp(0.0, f64::from(u16::MAX)) as u16
    }
}

fn addresses_overlap(left: &IoAddress, right: &IoAddress) -> bool {
    if left.area != right.area {
        return false;
    }
    if left.path.len() > 1 || right.path.len() > 1 {
        return left == right;
    }
    let interval = |address: &IoAddress| {
        let start = u64::from(address.byte) * 8
            + if address.size == IoSize::Bit {
                u64::from(address.bit)
            } else {
                0
            };
        let width = match address.size {
            IoSize::Bit => 1,
            IoSize::Byte => 8,
            IoSize::Word => 16,
            IoSize::DWord => 32,
            IoSize::LWord => 64,
            IoSize::Bytes(bytes) => u64::from(bytes) * 8,
        };
        (start, start.saturating_add(width))
    };
    let (left_start, left_end) = interval(left);
    let (right_start, right_end) = interval(right);
    left_start < right_end && right_start < left_end
}

fn simulation_config_digest(config: &SimulationConfig) -> String {
    // FNV-1a is used only as a stable configuration identity, not as a security hash.
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    for byte in format!("{config:?}").bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("fnv1a64:{hash:016x}")
}

fn derive_coupling_value(rule: &SignalCouplingRule, source: &Value) -> Result<Value, RuntimeError> {
    if let Some(threshold) = rule.threshold {
        let number = value_to_f64(source).unwrap_or(0.0);
        if number >= threshold {
            return Ok(rule
                .on_true
                .clone()
                .unwrap_or_else(|| default_value_for_size(rule.target.size, true)));
        }
        return Ok(rule
            .on_false
            .clone()
            .unwrap_or_else(|| default_value_for_size(rule.target.size, false)));
    }
    coerce_to_size(source, rule.target.size)
}

fn coerce_to_size(source: &Value, target_size: IoSize) -> Result<Value, RuntimeError> {
    match target_size {
        IoSize::Bit => Ok(Value::Bool(value_to_bool(source))),
        IoSize::Byte => Ok(Value::Byte(
            u8::try_from(value_to_u64(source)?).map_err(|_| RuntimeError::Overflow)?,
        )),
        IoSize::Word => Ok(Value::Word(
            u16::try_from(value_to_u64(source)?).map_err(|_| RuntimeError::Overflow)?,
        )),
        IoSize::DWord => Ok(Value::DWord(
            u32::try_from(value_to_u64(source)?).map_err(|_| RuntimeError::Overflow)?,
        )),
        IoSize::LWord => Ok(Value::LWord(value_to_u64(source)?)),
        IoSize::Bytes(len) => {
            let text = value_to_text(source)?;
            if text.len() > len as usize {
                return Err(RuntimeError::Overflow);
            }
            Ok(Value::String(text.into()))
        }
    }
}

fn value_to_bool(value: &Value) -> bool {
    match value {
        Value::Bool(flag) => *flag,
        _ => value_to_f64(value).unwrap_or(0.0) != 0.0,
    }
}

fn value_to_u64(value: &Value) -> Result<u64, RuntimeError> {
    let number = value_to_f64(value).ok_or(RuntimeError::TypeMismatch)?;
    if !number.is_finite() || number < 0.0 {
        return Err(RuntimeError::TypeMismatch);
    }
    Ok(number as u64)
}

fn value_to_f64(value: &Value) -> Option<f64> {
    match value {
        Value::Bool(flag) => Some(if *flag { 1.0 } else { 0.0 }),
        Value::SInt(v) => Some(*v as f64),
        Value::Int(v) => Some(*v as f64),
        Value::DInt(v) => Some(*v as f64),
        Value::LInt(v) => Some(*v as f64),
        Value::USInt(v) => Some(*v as f64),
        Value::UInt(v) => Some(*v as f64),
        Value::UDInt(v) => Some(*v as f64),
        Value::ULInt(v) => Some(*v as f64),
        Value::Real(v) => Some(*v as f64),
        Value::LReal(v) => Some(*v),
        Value::Byte(v) => Some(*v as f64),
        Value::Word(v) => Some(*v as f64),
        Value::DWord(v) => Some(*v as f64),
        Value::LWord(v) => Some(*v as f64),
        _ => None,
    }
}

fn value_to_text(value: &Value) -> Result<String, RuntimeError> {
    match value {
        Value::String(text) => Ok(text.to_string()),
        Value::WString(text) => Ok(text.clone()),
        Value::Char(value) => Ok(char::from(*value).to_string()),
        Value::WChar(value) => char::from_u32(u32::from(*value))
            .map(|ch| ch.to_string())
            .ok_or(RuntimeError::TypeMismatch),
        _ => Err(RuntimeError::TypeMismatch),
    }
}

fn parse_io_value(text: &str, size: IoSize) -> Result<Value, RuntimeError> {
    let trimmed = text.trim();
    let upper = trimmed.to_ascii_uppercase();
    match size {
        IoSize::Bit => match upper.as_str() {
            "TRUE" | "1" => Ok(Value::Bool(true)),
            "FALSE" | "0" => Ok(Value::Bool(false)),
            _ => Err(RuntimeError::InvalidConfig(
                format!("invalid BOOL simulation value '{trimmed}'").into(),
            )),
        },
        IoSize::Byte => Ok(Value::Byte(
            u8::try_from(parse_u64(trimmed)?).map_err(|_| RuntimeError::Overflow)?,
        )),
        IoSize::Word => Ok(Value::Word(
            u16::try_from(parse_u64(trimmed)?).map_err(|_| RuntimeError::Overflow)?,
        )),
        IoSize::DWord => Ok(Value::DWord(
            u32::try_from(parse_u64(trimmed)?).map_err(|_| RuntimeError::Overflow)?,
        )),
        IoSize::LWord => Ok(Value::LWord(parse_u64(trimmed)?)),
        IoSize::Bytes(len) => {
            let text = trimmed.trim_matches('\'');
            if text.len() > len as usize {
                return Err(RuntimeError::Overflow);
            }
            Ok(Value::String(text.into()))
        }
    }
}

fn duration_from_millis(name: &str, millis: u64) -> Result<Duration, RuntimeError> {
    let refused = || invalid_config(format!("{name} must be <= {MAX_DURATION_MILLIS}"));
    if millis > MAX_DURATION_MILLIS {
        return Err(refused());
    }
    i64::try_from(millis)
        .ok()
        .and_then(Duration::checked_from_millis)
        .ok_or_else(refused)
}

fn parse_u64(text: &str) -> Result<u64, RuntimeError> {
    let trimmed = text.trim();
    if let Some(hex) = trimmed
        .strip_prefix("0x")
        .or_else(|| trimmed.strip_prefix("0X"))
    {
        return u64::from_str_radix(hex, 16).map_err(|err| {
            if matches!(
                err.kind(),
                IntErrorKind::PosOverflow | IntErrorKind::NegOverflow
            ) {
                RuntimeError::Overflow
            } else {
                RuntimeError::InvalidConfig(format!("invalid hex value '{trimmed}': {err}").into())
            }
        });
    }
    trimmed.parse::<u64>().map_err(|err| {
        if matches!(
            err.kind(),
            IntErrorKind::PosOverflow | IntErrorKind::NegOverflow
        ) {
            RuntimeError::Overflow
        } else {
            RuntimeError::InvalidConfig(format!("invalid numeric value '{trimmed}': {err}").into())
        }
    })
}

fn default_value_for_size(size: IoSize, active: bool) -> Value {
    match size {
        IoSize::Bit => Value::Bool(active),
        IoSize::Byte => Value::Byte(if active { 1 } else { 0 }),
        IoSize::Word => Value::Word(if active { 1 } else { 0 }),
        IoSize::DWord => Value::DWord(if active { 1 } else { 0 }),
        IoSize::LWord => Value::LWord(if active { 1 } else { 0 }),
        IoSize::Bytes(_) => Value::String(if active { "TRUE" } else { "FALSE" }.into()),
    }
}

fn invalid_config(message: impl Into<String>) -> RuntimeError {
    RuntimeError::InvalidConfig(SmolStr::new(message.into()))
}

fn simulation_fault(message: impl Into<String>) -> RuntimeError {
    RuntimeError::SimulationFault(SmolStr::new(message.into()))
}

#[cfg(test)]
#[path = "simulation_contract_tests.rs"]
mod contract_tests;
#[cfg(test)]
#[path = "simulation_duration_tests.rs"]
mod duration_tests;
#[cfg(test)]
#[path = "simulation/values_tests.rs"]
mod values_tests;
