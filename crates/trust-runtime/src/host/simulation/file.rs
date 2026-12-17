//! `simulation.toml` as the runtime reads it (specification 11 §6.9.4 and §6.9.4.1, specification
//! 46 §3): each table and setting of the file, with the description of each beside the field that
//! the runtime reads it into, which the language server's hover shows (specification 14 §6.6.12),
//! and the checks that turn the file into a [`SimulationConfig`].

use schemars::JsonSchema;
use serde::Deserialize;
use smol_str::SmolStr;

use super::plant::{build_config as build_plant_config, PlantEventSection, PlantSection};
use super::{
    addresses_overlap, duration_from_millis, invalid_config, parse_io_value, PhysicsBackend,
    PhysicsConfig, PhysicsJointConfig, PhysicsJointKind, PlantSystemConfig, SignalCouplingRule,
    SimulationConfig, SimulationDisturbance, SimulationDisturbanceKind,
};
use crate::config::choices::one_of;
use crate::config::Refused;
use crate::error::RuntimeError;
use crate::io::{IoAddress, IoSize};
use crate::memory::IoArea;
use crate::simulation::values;

/// The JSON Schema of `simulation.toml`: each table and setting that the runtime accepts, with the
/// description that it keeps beside the field that it reads the setting into. The language
/// server's hover reads it (specification 14 §6.6.12).
#[must_use]
pub fn simulation_toml_schema() -> serde_json::Value {
    schemars::schema_for!(SimulationToml).into()
}

/// The simulation configuration of the `simulation.toml` text `text`, read from `source`, which
/// names the file in an error.
pub(super) fn read(text: &str, source: &str) -> Result<SimulationConfig, RuntimeError> {
    read_simulation_toml(text).map_err(|refused| match refused {
        Refused::Toml(err) => RuntimeError::InvalidConfig(
            format!("{source}: invalid simulation config: {err}").into(),
        ),
        Refused::Settings(error) => error,
    })
}

/// The simulation configuration of the `simulation.toml` text `text`: TOML's refusal of the text,
/// with the bytes that it names, else the runtime's refusal of a setting's value (specification
/// 14 §6.6.12).
pub(crate) fn read_simulation_toml(text: &str) -> Result<SimulationConfig, Refused> {
    let raw: SimulationToml = toml::from_str(text).map_err(Refused::Toml)?;
    raw.into_config().map_err(Refused::Settings)
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct SimulationToml {
    /// How the simulation runs: whether it is on, the seed of its random values, how much faster
    /// than real time it runs, and how its plants step.
    simulation: Option<SimulationSection>,
    /// Virtual wiring: each entry gives an input of the program the value of one of its outputs,
    /// or one of two values by a threshold, after a delay.
    couplings: Option<Vec<CouplingSection>>,
    /// Events at set simulation times: each writes a value to an input of the program, or faults
    /// the runtime.
    disturbances: Option<Vec<DisturbanceSection>>,
    /// Simulated joints that turn while an output of the program enables them and report their
    /// angle as encoder counts on an input.
    physics: Option<PhysicsSection>,
    /// The simulated plants: models of the process, each of which reads commands of the program,
    /// from its outputs, memory or variables, and writes its measurements back to the program.
    /// Each entry names its model, its commands and measurements, and its model's parameters.
    plants: Option<Vec<PlantSection>>,
    /// Events that change a plant at a set simulation time: they set or add to its state, set a
    /// parameter or its sensor's bias, stick or release its actuator, or reset it.
    plant_events: Option<Vec<PlantEventSection>>,
}

#[derive(Debug, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct SimulationSection {
    /// Whether the simulation runs: its couplings, disturbances, physics and plants. Absent: it
    /// runs when the file has a coupling, a disturbance, a plant that is not switched off, or
    /// physics that is on with at least one joint. `false` stops all of them, also when the file
    /// has some. `trust-runtime run --simulation`, or a `--time-scale` above 1, turns it on
    /// whatever the file says. While it runs, `trust-runtime run` refuses to start with a physical
    /// I/O driver that `io.toml` switches on.
    enabled: Option<bool>,
    /// The seed of the simulation's random values, such as a plant's noise, so that a run can be
    /// replayed: a whole number from 0 to 18446744073709551615, or `"random"` for a new seed from
    /// the operating system at each start, which the runtime logs as `simulation_seed` before the
    /// first cycle and the simulation's status and its trace give. Absent: `0`.
    seed: Option<SeedSelection>,
    /// How many times faster than real time the simulation runs: a whole number from 1 to 100.
    /// It applies only while the simulation runs; `trust-runtime run --time-scale` above 1
    /// replaces it. Absent: `1`.
    #[schemars(with = "Option<u32>")]
    time_scale: Option<toml::Value>,
    /// The fixed step by which a plant advances, in simulation milliseconds, for every plant
    /// that does not set its own `step_ms`. At least 1. Absent: `10`.
    plant_step_ms: Option<u64>,
    /// The most steps that a plant may compute after one scan to catch up with the time that has
    /// passed. A plant that needs more faults the simulation, rather than leave out time or take
    /// larger steps. At least 1. Absent: `10000`.
    max_plant_substeps_per_cycle: Option<usize>,
    /// How many of its latest completed steps each plant keeps for the trace, 0 to 100000; `0`
    /// keeps none. Absent: `0`.
    plant_trace_capacity: Option<usize>,
}

/// A whole number, or the text `"random"`. A value of neither kind, such as `-1`, is refused in the
/// words of another text's refusal, rather than serde's, which name this type.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(
    untagged,
    expecting = "simulation.seed must be an integer from 0 to 18446744073709551615 or 'random'"
)]
enum SeedSelection {
    Integer(u64),
    Name(String),
}

impl SeedSelection {
    fn resolve(self) -> Result<u64, RuntimeError> {
        match self {
            Self::Integer(value) => Ok(value),
            Self::Name(name) if name == "random" => {
                let mut bytes = [0_u8; 8];
                getrandom::fill(&mut bytes).map_err(|error| {
                    RuntimeError::InvalidConfig(
                        format!("failed to obtain simulation seed from operating system: {error}")
                            .into(),
                    )
                })?;
                Ok(u64::from_le_bytes(bytes))
            }
            Self::Name(name) => Err(RuntimeError::InvalidConfig(
                format!(
                    "simulation.seed must be an integer from 0 to 18446744073709551615 or \
                     'random', got '{name}'"
                )
                .into(),
            )),
        }
    }
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct CouplingSection {
    /// The output of the program that the coupling reads: a `%Q` address, such as `%QX0.0` or
    /// `%QW2`.
    source: String,
    /// The input of the program that the coupling writes: a `%I` address, such as `%IX0.0` or
    /// `%IW2`. Other couplings may write the same input; a plant's or a joint's feedback may not.
    target: String,
    /// A finite number that makes the coupling a switch: a source value at or above it writes
    /// `on_true` to the target, a lower one `on_false`. Absent: the target gets the source's
    /// value, a bit `TRUE` for any value other than zero; a value that does not fit the target,
    /// such as 256 for a byte, faults the runtime.
    threshold: Option<f64>,
    /// How long after the source changes the target gets its value, in simulation milliseconds.
    /// The value reaches the program at the start of the first scan after that. Absent: `0`.
    delay_ms: Option<u64>,
    /// The value written to the target when the source is at or above `threshold`, as text that
    /// fits the target, such as `TRUE` or `100`. Needs `threshold`. Absent: `TRUE` for a bit,
    /// `1` for a number.
    on_true: Option<String>,
    /// The value written to the target when the source is below `threshold`, as text that fits
    /// the target, such as `FALSE` or `0`. Needs `threshold`. Absent: `FALSE` for a bit, `0` for
    /// a number.
    on_false: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct DisturbanceSection {
    /// When the event happens, in simulation milliseconds from the start. Events at the same
    /// time happen in the order of the file.
    at_ms: u64,
    /// What the event does. The case does not matter. Absent: `set`.
    #[schemars(extend("oneOf" = one_of(&values::DISTURBANCE_KIND)))]
    kind: Option<String>,
    /// The input that a `set` event writes: a `%I` address, such as `%IX8.0`. Required for
    /// `set`.
    target: Option<String>,
    /// The value that a `set` event writes, as text that fits the target, such as `TRUE` or
    /// `250`. Required for `set`.
    value: Option<String>,
    /// The text of the fault that a `fault` event raises. Absent: `simulated fault injection`.
    message: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct PhysicsSection {
    /// Whether the joints move. Absent: `true`. Physics that is off, or has no joint, does not
    /// make the simulation run by itself.
    enabled: Option<bool>,
    /// The physics engine. The case does not matter. Absent: `in_tree_rapier`.
    #[schemars(extend("oneOf" = one_of(&values::PHYSICS_BACKEND)))]
    backend: Option<String>,
    /// The simulation time of one physics step, in milliseconds: at each scan the joints take every
    /// whole step of the simulation time since the previous scan, and the rest counts toward the
    /// next scan, as a plant's steps do. More steps after one scan than
    /// `max_plant_substeps_per_cycle` of `[simulation]` are a simulation fault. At least 1.
    /// Absent: `10`.
    step_ms: Option<u64>,
    /// How many encoder counts one radian of a joint's angle gives, for each joint that does not
    /// set its own: a finite number above 0. Absent: `1000.0`.
    encoder_counts_per_radian: Option<f64>,
    /// The joints, each turned by one output of the program and reporting its angle on one
    /// input. Absent: none.
    joints: Option<Vec<PhysicsJointSection>>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct PhysicsJointSection {
    /// The joint's name, unique among the joints.
    id: String,
    /// The kind of joint. The case does not matter.
    #[schemars(extend("oneOf" = one_of(&values::JOINT_KIND)))]
    kind: String,
    /// The output bit of the program that turns the joint while it is `TRUE`: a `%QX` address,
    /// such as `%QX0.0`.
    enable_source: String,
    /// The input word of the program that gets the joint's angle as encoder counts: the angle in
    /// radians times `encoder_counts_per_radian`, rounded and kept within 0 to 65535, so that an
    /// angle below 0 gives 0. A `%IW` address, such as `%IW0`. It is written on each scan in which
    /// the joint is enabled; a joint that is switched off keeps its angle, and the input its last
    /// value. No coupling and no other joint may write it, nor a plant while physics is on.
    feedback_target: String,
    /// How fast the joint turns while it is enabled, in radians per second of simulation time: in
    /// each physics step of a scan in which `enable_source` is `TRUE`, the joint turns by this
    /// speed times `step_ms` of `[physics]`. A finite number; a negative one turns it the other
    /// way. The joint starts at angle 0. Absent: `0.0`.
    velocity_rad_per_s: Option<f64>,
    /// The smallest angle that the joint reaches, in radians: a finite number, not above
    /// `upper_rad`. Absent: `0.0`.
    lower_rad: Option<f64>,
    /// The largest angle that the joint reaches, in radians: a finite number. Absent: a quarter
    /// turn, about `1.5708`.
    upper_rad: Option<f64>,
    /// How many encoder counts one radian of this joint's angle gives: a finite number above 0.
    /// Absent: `encoder_counts_per_radian` of `[physics]`.
    encoder_counts_per_radian: Option<f64>,
}

/// Reads `[simulation] time_scale`: an absent value is 1. Only whole numbers from 1 to 100 are
/// accepted (specification 46, §6.1 item 5).
fn time_scale_from_toml(value: Option<toml::Value>) -> Result<u32, RuntimeError> {
    let Some(value) = value else {
        return Ok(1);
    };
    let message = match value {
        toml::Value::Integer(scale) => match crate::scheduler::validate_time_scale(scale) {
            Ok(scale) => return Ok(scale),
            Err(message) => message,
        },
        other => crate::scheduler::time_scale_not_whole_message(other),
    };
    Err(RuntimeError::InvalidConfig(
        format!("simulation.time_scale {message}").into(),
    ))
}

impl SimulationToml {
    fn into_config(self) -> Result<SimulationConfig, RuntimeError> {
        let section = self.simulation.unwrap_or_default();
        let effective_seed = section
            .seed
            .map(SeedSelection::resolve)
            .transpose()?
            .unwrap_or(0);
        let couplings = self
            .couplings
            .unwrap_or_default()
            .into_iter()
            .map(CouplingSection::into_rule)
            .collect::<Result<Vec<_>, _>>()?;
        let mut disturbances = self
            .disturbances
            .unwrap_or_default()
            .into_iter()
            .map(DisturbanceSection::into_disturbance)
            .collect::<Result<Vec<_>, _>>()?;
        disturbances.sort_by_key(|entry| entry.at.as_nanos());
        let physics = self.physics.map(PhysicsSection::into_config).transpose()?;
        validate_physics_targets(&couplings, physics.as_ref())?;
        let plant_trace_capacity = section.plant_trace_capacity.unwrap_or(0);
        if plant_trace_capacity > 100_000 {
            return Err(RuntimeError::InvalidConfig(
                "simulation.plant_trace_capacity must not exceed 100000".into(),
            ));
        }
        let plant_system = build_plant_config(
            self.plants.unwrap_or_default(),
            self.plant_events.unwrap_or_default(),
            section.plant_step_ms,
            section.max_plant_substeps_per_cycle,
            effective_seed,
            plant_trace_capacity,
        )?;
        validate_plant_targets(&plant_system, &couplings, physics.as_ref())?;

        let has_physics = physics
            .as_ref()
            .is_some_and(|physics| physics.enabled && !physics.joints.is_empty());
        let has_rules = !couplings.is_empty()
            || !disturbances.is_empty()
            || has_physics
            || !plant_system.plants.is_empty();
        let enabled = section.enabled.unwrap_or(has_rules);
        let time_scale = time_scale_from_toml(section.time_scale)?;
        Ok(SimulationConfig {
            enabled,
            seed: effective_seed,
            time_scale,
            couplings,
            disturbances,
            physics,
            plant_system,
        })
    }
}

impl CouplingSection {
    fn into_rule(self) -> Result<SignalCouplingRule, RuntimeError> {
        let source = IoAddress::parse(self.source.as_str())?;
        let target = IoAddress::parse(self.target.as_str())?;
        if source.area != IoArea::Output {
            return Err(RuntimeError::InvalidConfig(
                format!("coupling source must be %Q*, got {}", self.source).into(),
            ));
        }
        if target.area != IoArea::Input {
            return Err(RuntimeError::InvalidConfig(
                format!("coupling target must be %I*, got {}", self.target).into(),
            ));
        }
        if let Some(threshold) = self.threshold {
            validate_finite("couplings.threshold", threshold)?;
        }
        if self.threshold.is_none() && (self.on_true.is_some() || self.on_false.is_some()) {
            return Err(RuntimeError::InvalidConfig(
                "coupling on_true/on_false require threshold".into(),
            ));
        }
        let on_true = self
            .on_true
            .as_deref()
            .map(|text| parse_io_value(text, target.size))
            .transpose()?;
        let on_false = self
            .on_false
            .as_deref()
            .map(|text| parse_io_value(text, target.size))
            .transpose()?;
        Ok(SignalCouplingRule {
            source,
            target,
            threshold: self.threshold,
            delay: duration_from_millis("couplings.delay_ms", self.delay_ms.unwrap_or(0))?,
            on_true,
            on_false,
        })
    }
}

impl DisturbanceSection {
    fn into_disturbance(self) -> Result<SimulationDisturbance, RuntimeError> {
        let at = duration_from_millis("disturbances.at_ms", self.at_ms)?;
        let kind_name = self.kind.unwrap_or_else(|| "set".to_string());
        if kind_name.eq_ignore_ascii_case("fault") {
            let message = self
                .message
                .unwrap_or_else(|| "simulated fault injection".to_string());
            return Ok(SimulationDisturbance {
                at,
                kind: SimulationDisturbanceKind::Fault {
                    message: SmolStr::new(message),
                },
            });
        }
        if !kind_name.eq_ignore_ascii_case("set") {
            return Err(RuntimeError::InvalidConfig(
                format!("unsupported disturbance kind '{kind_name}'").into(),
            ));
        }
        let target_text = self.target.ok_or_else(|| {
            RuntimeError::InvalidConfig("disturbance target required for kind=set".into())
        })?;
        let target = IoAddress::parse(target_text.as_str())?;
        if target.area != IoArea::Input {
            return Err(RuntimeError::InvalidConfig(
                format!("disturbance target must be %I*, got {target_text}").into(),
            ));
        }
        let value_text = self.value.ok_or_else(|| {
            RuntimeError::InvalidConfig("disturbance value required for kind=set".into())
        })?;
        let value = parse_io_value(value_text.as_str(), target.size)?;
        Ok(SimulationDisturbance {
            at,
            kind: SimulationDisturbanceKind::SetInput { target, value },
        })
    }
}

impl PhysicsSection {
    fn into_config(self) -> Result<PhysicsConfig, RuntimeError> {
        let backend = parse_physics_backend(self.backend.as_deref().unwrap_or("in_tree_rapier"))?;
        let step_ms = self.step_ms.unwrap_or(10);
        if step_ms == 0 {
            return Err(invalid_config("physics.step_ms must be >= 1"));
        }
        let step = duration_from_millis("physics.step_ms", step_ms)?;
        let encoder_counts_per_radian = self.encoder_counts_per_radian.unwrap_or(1000.0);
        validate_positive_finite(
            "physics.encoder_counts_per_radian",
            encoder_counts_per_radian,
        )?;
        let joints = self
            .joints
            .unwrap_or_default()
            .into_iter()
            .map(|joint| joint.into_config(encoder_counts_per_radian))
            .collect::<Result<Vec<_>, _>>()?;
        Ok(PhysicsConfig {
            enabled: self.enabled.unwrap_or(true),
            backend,
            step,
            encoder_counts_per_radian,
            joints,
        })
    }
}

impl PhysicsJointSection {
    fn into_config(
        self,
        default_encoder_counts_per_radian: f64,
    ) -> Result<PhysicsJointConfig, RuntimeError> {
        let kind = parse_physics_joint_kind(self.kind.as_str())?;
        let enable_source = IoAddress::parse(self.enable_source.as_str())?;
        validate_physics_enable_address(&enable_source, self.enable_source.as_str())?;
        let feedback_target = IoAddress::parse(self.feedback_target.as_str())?;
        validate_physics_feedback_address(&feedback_target, self.feedback_target.as_str())?;

        let velocity_rad_per_s = self.velocity_rad_per_s.unwrap_or(0.0);
        validate_finite("physics.joints.velocity_rad_per_s", velocity_rad_per_s)?;
        let lower_rad = self.lower_rad.unwrap_or(0.0);
        validate_finite("physics.joints.lower_rad", lower_rad)?;
        let upper_rad = self.upper_rad.unwrap_or(std::f64::consts::FRAC_PI_2);
        validate_finite("physics.joints.upper_rad", upper_rad)?;
        if lower_rad > upper_rad {
            return Err(invalid_config(
                "physics.joints.lower_rad must be <= physics.joints.upper_rad",
            ));
        }
        let encoder_counts_per_radian = self
            .encoder_counts_per_radian
            .unwrap_or(default_encoder_counts_per_radian);
        validate_positive_finite(
            "physics.joints.encoder_counts_per_radian",
            encoder_counts_per_radian,
        )?;

        Ok(PhysicsJointConfig {
            id: SmolStr::new(self.id),
            kind,
            enable_source,
            feedback_target,
            velocity_rad_per_s,
            lower_rad,
            upper_rad,
            encoder_counts_per_radian,
        })
    }
}

fn parse_physics_backend(text: &str) -> Result<PhysicsBackend, RuntimeError> {
    if text.eq_ignore_ascii_case("in_tree_rapier") {
        return Ok(PhysicsBackend::InTreeRapier);
    }
    Err(invalid_config(format!(
        "unsupported physics backend '{text}', expected 'in_tree_rapier'"
    )))
}

fn parse_physics_joint_kind(text: &str) -> Result<PhysicsJointKind, RuntimeError> {
    if text.eq_ignore_ascii_case("revolute") {
        return Ok(PhysicsJointKind::Revolute);
    }
    Err(invalid_config(format!(
        "unsupported physics joint kind '{text}', expected 'revolute'"
    )))
}

fn validate_physics_enable_address(
    address: &IoAddress,
    original: &str,
) -> Result<(), RuntimeError> {
    if address.area != IoArea::Output || address.size != IoSize::Bit {
        return Err(invalid_config(format!(
            "physics enable_source must be a %QX bit address, got {original}"
        )));
    }
    Ok(())
}

fn validate_physics_feedback_address(
    address: &IoAddress,
    original: &str,
) -> Result<(), RuntimeError> {
    if address.area != IoArea::Input || address.size != IoSize::Word {
        return Err(invalid_config(format!(
            "physics feedback_target must be a %IW word address, got {original}"
        )));
    }
    Ok(())
}

fn validate_physics_targets(
    couplings: &[SignalCouplingRule],
    physics: Option<&PhysicsConfig>,
) -> Result<(), RuntimeError> {
    let Some(physics) = physics else {
        return Ok(());
    };
    for (idx, joint) in physics.joints.iter().enumerate() {
        if physics.joints[..idx]
            .iter()
            .any(|previous| previous.id == joint.id)
        {
            return Err(invalid_config(format!(
                "duplicate physics joint id '{}'",
                joint.id
            )));
        }
        if couplings
            .iter()
            .any(|coupling| addresses_overlap(&coupling.target, &joint.feedback_target))
        {
            return Err(invalid_config(format!(
                "physics feedback target {} conflicts with coupling target",
                joint.feedback_target
            )));
        }
        if physics.joints[..idx]
            .iter()
            .any(|previous| addresses_overlap(&previous.feedback_target, &joint.feedback_target))
        {
            return Err(invalid_config(format!(
                "physics feedback target {} conflicts with another physics joint target",
                joint.feedback_target
            )));
        }
    }
    Ok(())
}

fn validate_plant_targets(
    plants: &PlantSystemConfig,
    couplings: &[SignalCouplingRule],
    physics: Option<&PhysicsConfig>,
) -> Result<(), RuntimeError> {
    for (plant_id, target) in plants.feedback_targets() {
        if couplings
            .iter()
            .any(|coupling| addresses_overlap(target, &coupling.target))
        {
            return Err(invalid_config(format!(
                "plant '{plant_id}' feedback target {target} conflicts with coupling target"
            )));
        }
        if physics.is_some_and(|physics| {
            physics.enabled
                && physics
                    .joints
                    .iter()
                    .any(|joint| addresses_overlap(target, &joint.feedback_target))
        }) {
            return Err(invalid_config(format!(
                "plant '{plant_id}' feedback target {target} conflicts with physics feedback target"
            )));
        }
    }
    Ok(())
}

fn validate_positive_finite(name: &str, value: f64) -> Result<(), RuntimeError> {
    validate_finite(name, value)?;
    if value <= 0.0 {
        return Err(invalid_config(format!("{name} must be > 0")));
    }
    Ok(())
}

fn validate_finite(name: &str, value: f64) -> Result<(), RuntimeError> {
    if !value.is_finite() {
        return Err(invalid_config(format!("{name} must be finite")));
    }
    Ok(())
}

#[cfg(test)]
#[path = "file_tests.rs"]
mod tests;
