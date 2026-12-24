# `simulation.toml`

`simulation.toml` lets you run deterministic dynamic plants, virtual wiring,
and timed fault injection without touching real hardware. Plant models are
deliberately imperfectible: actuator limits, model mismatch, noise, drift,
quantisation, dropout, and scenario events can be combined with a replay seed.

## Example

```toml
[simulation]
enabled = true
seed = 42
time_scale = 8
plant_step_ms = 100
max_plant_substeps_per_cycle = 10000
plant_trace_capacity = 1000

[[plants]]
id = "reference-fopdt"
model = "first_order_dead_time"
command_sources = ["%QL0"]
feedback_targets = ["%IL0"]
initial_state = [0.0]

[plants.parameters]
gain = 1.0
time_constant_s = 1.0
dead_time_s = 0.5

[plants.actuator]
minimum = 0.0
maximum = 100.0
rate_up_per_s = 10.0
rate_down_per_s = 10.0

[plants.validity]
input_minimum = [0.0]
input_maximum = [100.0]
state_minimum = [-10.0]
state_maximum = [110.0]
output_minimum = [-10.0]
output_maximum = [110.0]
out_of_range = "fault"

[[plants.uncertainties]]
id = "sensor-noise"
target = "measurement"
channel = 0
mode = "add"
generator = "normal_approx_white"
standard_deviation = 0.01

[[couplings]]
source = "%QX8.0"
target = "%IX8.0"
delay_ms = 100

[[disturbances]]
at_ms = 250
kind = "set"
target = "%IX8.0"
value = "TRUE"

[[disturbances]]
at_ms = 1800
kind = "fault"
message = "tutorial simulated input dropout"

[physics]
enabled = true
backend = "in_tree_rapier"
step_ms = 10
encoder_counts_per_radian = 1000.0

[[physics.joints]]
id = "axis-1"
kind = "revolute"
enable_source = "%QX8.1"
feedback_target = "%IW10"
velocity_rad_per_s = 1.0
lower_rad = 0.0
upper_rad = 1.570796
```

## Sections

### `[simulation]`

| Key | Type | Default | Notes |
| --- | --- | --- | --- |
| `enabled` | bool | inferred | Whether the simulation runs. Absent: it runs when the file has a coupling, a disturbance, an enabled plant, or enabled physics with at least one joint. `false` turns all of them off. |
| `seed` | integer or `"random"` | `0` | Replay seed. `"random"` takes a new seed from the operating system at each start; the runtime logs it as the line `simulation_seed` before the first cycle, and the plant status and the trace give it. |
| `time_scale` | integer | `1` | Simulation time acceleration factor, from `1` to `100`. |
| `plant_step_ms` | integer | `10` | Default fixed plant integration step; at least `1`. |
| `max_plant_substeps_per_cycle` | integer | `10000` | Catch-up bound before a visible simulation fault; at least `1`. |
| `plant_trace_capacity` | integer | `0` | Bounded completed-substep rows retained per plant; maximum `100000`. |

`trust-runtime run` with the simulation enabled rejects enabled physical I/O
drivers. The nonphysical `simulated` (`sim`, `noop`) and `loopback` drivers
remain available; disabled drivers do not block startup. The first version has
no mixed physical/simulated output policy. The simulator of a machine test
(`trust-runtime simulate`, which trust-sim and `trust-dev replay` start) starts
no I/O driver at all, so it runs a project whose `io.toml` enables a physical
one, such as a chip's project, as any other.

### `[[plants]]`

Each enabled plant reads numeric PLC outputs after a scan, advances only on its
fixed simulation-time step, and queues numeric PLC inputs for the next
pre-cycle boundary. Supported models are `static_gain`, `first_order`,
`first_order_dead_time`, `integrator`, `integrator_dead_time`, `gravity_tank`,
`gravity_tank_cascade`, `piecewise_linear`, `robot_joint`, `second_order`,
`state_space`, and `discrete_state_space`. Optional
`[plants.validity]` input, state, and output bounds fault and roll back the
complete substep when a local model leaves its declared engineering region;
they are simulation evidence, not a physical safety interlock.

| Key | Type | Required | Notes |
| --- | --- | --- | --- |
| `id` | string | yes | Plant identity: a letter `a`–`z` or `A`–`Z`, then such letters, digits, `_` or `-`; case-sensitive and unique. |
| `name` | string | no | Display name, not only spaces; default the `id`. |
| `description` | string | no | Notes on the process; no effect on the simulation. |
| `model` | string | yes | One of the models in the table below. |
| `command_sources` | array of strings | yes | One command per model input: a `%Q` or `%M` address, or the path of an unaddressed program variable, of a `BOOL` (read as 0 or 1), integer, bit-string (read unsigned), `REAL` or `LREAL` type. Several plants may read the same command. |
| `feedback_targets` | array of strings | yes | One target per model output: a `%I` address, the path of an unaddressed program variable that the program only reads and that is no constant (the plant faults at its first publish on a constant), or `pid:` and the path of a Control library `PID`, whose measurement it replaces. A `BOOL` target takes 0 as `FALSE` and 1 as `TRUE`; any other value faults the plant. |
| `actuator_feedback_targets` | array of tables | no | One `{ address = "%IL8" }` or `{}` per command: the value that the actuator applies, in the command's units. Needs a nonzero `input_scale`. |
| `step_ms` | integer | no | Fixed plant step, at least `1`; default `[simulation] plant_step_ms`. |
| `initial_state` | array of floats | no | One value per model state; default all `0`. For `integrator`, `integrator_dead_time` and `second_order` the first state is the output less `output_bias`. |
| `initial_input` | array of floats | no | One value per command, in model units, before the first command; default all `0`. |
| `input_scale`, `input_offset` | array of floats | no | Per command: model input = `input_scale` × command + `input_offset`; defaults `1` and `0`. |
| `output_scale`, `output_offset` | array of floats | no | Per target: written value = `output_scale` × measurement + `output_offset`; defaults `1` and `0`. |
| `enabled` | bool | no | `false` switches the plant off; default `true`. |
| `[plants.parameters]` | table | yes | The model's parameters, from the table below; a key of another model is refused. |
| `[plants.actuator]`, `[[plants.actuators]]` | table | no | The actuator of a one-command plant, or one per command: limits, rates, deadband, stiction, lag, characteristic, kind. |
| `[[plants.uncertainties]]` | tables | no | Noise, drift, quantisation, dropout and parameter changes, drawn from the `seed`. |
| `[plants.validity]` | table | no | The ranges in which the model holds, in model units; outside them the plant faults and its step is undone. An output is checked before sensor bias, measurement effects and `output_scale`. |

A feedback target belongs to one writer: no other plant or coupling may write
a target that overlaps it, as `%IW2` overlaps `%IL0`, nor a physics joint while
physics is enabled.

A command source or a feedback target may name a variable of the program that
has no address, such as `command_sources = ["Main.Command"]` or
`feedback_targets = ["GVL_IO.lrLevel"]`; the plant converts a variable of type
`BOOL`, which it reads as 0 or 1 and writes from 0 or 1 alone, an integer type,
a bit string, which it reads and writes unsigned, `REAL` or `LREAL`. A feedback target `pid:Main.TIC101` gives its measurement to the
Control library's `PID` instance `Main.TIC101` in place of the one that the
program passes it. In VS Code, such a name, and the name after `pid:`, shows the
hover of its declaration and goes to it (`F12`), follows a rename in the
program, and is underlined as an error where the plant would fault at its first
publish: a name that names nothing, a variable whose value the plant does not
convert, and after `pid:` what is no Control library `PID` with the simulation
members `HeldMeasurement` and `MeasurementHeld` (see
[Editing them in VS Code](index.md#editing-them-in-vs-code)).

Compile (`trust-runtime check`) reads the file as the runtime reads it when it
starts, whatever `enabled` says, and VS Code shows what it refuses while the
file is open: a command source or a feedback target that is neither an address
nor a variable's path, such as `Main.Levels[1]`, a `pid:` command source, a
model given another number of signals than it takes, or a feedback target that
two plants write. The error is in the simulation's words, with the code
`config.simulation`.

Each model takes its own `[plants.parameters]` keys. A value in parentheses is
the default; every number is finite.

| Model | Commands → measurements | States | Parameters |
| --- | --- | --- | --- |
| `static_gain` | 1 → 1 | 0 | `gain` (`1`), `input_bias` (`0`), `output_bias` (`0`) |
| `first_order` | 1 → 1 | 1 | `time_constant_s` (required, > 0), `gain`, `input_bias`, `output_bias` |
| `first_order_dead_time` | 1 → 1 | 1 | those of `first_order`, `dead_time_s` (`0`, ≥ 0), `dead_time_max_s` (the longest dead time that the file sets; not below `dead_time_s`, at most 99997 plant steps), `initial_delayed_input` (`input_bias`) |
| `integrator` | 1 → 1 | 1 | `gain` (`1`), `input_bias` (`0`), `output_bias` (`0`), `state_minimum` and `state_maximum` (no limit; the minimum not above the maximum, and `initial_state` within them), which hold the state at the end of each plant step |
| `integrator_dead_time` | 1 → 1 | 1 | `gain` (`1`), `input_bias` (`0`), `output_bias` (`0`), `dead_time_s` (required, ≥ 0), `dead_time_max_s` (as for `first_order_dead_time`), `initial_delayed_input` (required) |
| `second_order` | 1 → 1 | 2 | `natural_frequency_rad_s` (required, > 0), `damping_ratio` (required, ≥ 0), `gain`, `input_bias`, `output_bias` |
| `piecewise_linear` | 1 → 1 | 0 | `input_points` (required, at least two, increasing), `output_points` (required, as many) |
| `gravity_tank` | 1 → 1 | 1 | `area_m2` (required, > 0), `outflow_coefficient_m2_sqrt_m_per_s` (required, ≥ 0) |
| `gravity_tank_cascade` | 1 → 2 | 2 | those of `gravity_tank`, for both tanks |
| `robot_joint` | 1 → 2 | 2 | `inertia_kg_m2` (required, > 0), `friction_smoothing_rad_s` (required, > 0), `gravity_torque_nm`, `viscous_friction_nm_s_per_rad`, `coulomb_friction_nm` (each `0`, ≥ 0) |
| `state_space` | m → p | n | `a` (n × n), `b` (n × m), `c` (p × n), `d` (p × m), all required; `input_delays_s` (one per command, `0`; in plant steps rounded up, at most 100000 less 3 per command in all) |
| `discrete_state_space` | m → p | n | `a`, `b`, `c`, `d` as for `state_space`, with one update x = A·x + B·u per plant step |

A delayed model keeps its commands for its longest dead time,
`dead_time_max_s`, so that a `set_parameter` event or a `parameter`
uncertainty may change `dead_time_s` while the plant runs. Where the file leaves
`dead_time_max_s` out, it is the longest dead time that the file sets, in
`dead_time_s` or in a `set_parameter` event. An event above a `dead_time_max_s`
that the file gives refuses the file; an uncertainty that takes the dead time
above `dead_time_max_s` faults the plant, naming both values. For a dead time
that varies, such as a conveyor's at changing speeds, give `dead_time_max_s`
the longest that the uncertainty may reach.

The model equations, the actuator, uncertainty and validity tables, the random
algorithm, the validation rules, and the numeric conformance oracles are
normative in
[Simulation plant models](https://github.com/johannesPettersson80/trust-platform/blob/main/docs/specs/46-simulation-plant-models.md).

For normal interactive authoring, use **truST: Open Devices & Connections**, add a
**Simulated plant** to a runtime, and edit the same fields in its **Settings**.
See the [simulation-first workflow](https://github.com/johannesPettersson80/trust-platform/blob/main/docs/guides/PLC_SIMULATION_WORKFLOW.md)
for the Tank example, model field summary, restart behavior, and safety limits.

#### `[plants.actuator]` and `[[plants.actuators]]`

The actuator is the device between a command and the model's input, such as a
valve, a drive or a heater. It works in model units, on the command after
`input_scale` and `input_offset`. A plant with one command may give
`[plants.actuator]`; any plant may instead give one `[[plants.actuators]]`
entry per command, in the order of `command_sources`, such as
`actuators = [{ minimum = 0.0, maximum = 100.0 }, {}]`, but not both. On each
step the actuator applies, in order, the on-off switching, the deadband, the
limits, stiction, the rate limits, the lag and the installed characteristic.

| Key | Type | Default | Notes |
| --- | --- | --- | --- |
| `minimum`, `maximum` | float | none | The lowest and highest value that the actuator applies; `minimum` ≤ `maximum`. |
| `rate_up_per_s`, `rate_down_per_s` | float | none | The fastest rise and fall, in model units per second, ≥ 0; `0` holds that direction. |
| `deadband` | float | `0` | A change of the command no larger than this from the last one taken is ignored. |
| `stiction_band` | float | `0` | The actuator holds until the command is more than this away, then breaks away. |
| `slip_jump` | float | `0` | The jump toward the command on breakaway, at most `stiction_band`. |
| `characteristic_exponent` | float | `1` | The installed characteristic, `minimum` + (`maximum` − `minimum`) × z^exponent for the position z from 0 to 1; > 0, and a value other than `1` needs `minimum` < `maximum`. |
| `lag_s` | float | `0` | The time constant of a first-order lag, ≥ 0. |
| `initial_applied` | float | the command's `initial_input` | Where the actuator starts, within the limits. |
| `kind` | string | `continuous` | `continuous` follows the command; `on-off` switches between `minimum` and `maximum`. |
| `minimum_on_s`, `minimum_off_s` | float | `0` | For `on-off`: the least time at `maximum`, or at `minimum`, before it may switch. |

An `on-off` actuator needs `minimum` < `maximum` and starts at the level that
`initial_applied` names. A command at or above the midpoint of the two levels
asks for `maximum` and a lower one for `minimum`; the actuator switches only
after it has held its level for `minimum_on_s` or `minimum_off_s`, counted
from its last switch or from the start.

#### `[[plants.uncertainties]]`

Each entry is one deliberate deviation from the plant's ideal model: noise,
drift, quantisation, a dropout or a changing parameter. Each draws from its own
random stream, fixed by `[simulation] seed`, the plant's `id` and the entry's
`id`, so a run replays exactly. Entries at the same target and channel act in
file order, each on the result of the one before.

| Key | Type | Required | Notes |
| --- | --- | --- | --- |
| `id` | string | yes | A letter `a`–`z` or `A`–`Z`, then such letters, digits, `_` or `-`; unique within the plant. |
| `target` | string | yes | `command` (after `input_scale`, before the actuator), `process_input` (what the actuator applies), `state` (after each step), `process_output` (the model's output, before the sensor), `measurement` (before `output_scale`) or `parameter`. |
| `mode` | string | yes | How the generated value g changes the value v: `add` (v + g), `multiply` (v × g), `replace` (g) or `hold` (the last value before the entry became active; for `process_input`, `process_output` and `measurement`). |
| `generator` | string | yes | One of the generators below. |
| `channel` | integer | per target | The command, state or feedback target, from `0`; every target but `parameter` needs it. |
| `parameter` | string | per target | For `parameter`: a single-number parameter of the model, such as `gain`, or a state-space matrix element, such as `a[0,1]`; checked when the file loads. |
| `start_s`, `end_s` | float | no | The simulation time from which the entry acts, default `0`, and from which it stops, default never. |

| Generator | Keys | Value |
| --- | --- | --- |
| `constant` | `value` | `value` |
| `pulse` | `value`, `duration_s` (> 0) | `value` for `duration_s` from `start_s` |
| `sine` | `amplitude`, `frequency_hz` (≥ 0), `phase_rad`, `bias` (`0`) | `bias` + `amplitude` × sin(2π × `frequency_hz` × t + `phase_rad`), t the simulation time |
| `uniform_white` | `minimum` < `maximum` | an even sample from `minimum` up to `maximum` |
| `normal_approx_white` | `standard_deviation` (≥ 0), `mean` (`0`) | a nearly normal sample |
| `colored_noise` | `standard_deviation` (≥ 0), `correlation_time_s` (> 0) | noise correlated over `correlation_time_s` |
| `random_walk` | `diffusion_per_sqrt_s` (≥ 0), optional `minimum` and `maximum` | a drift whose spread grows with the square root of time |
| `quantise` | `quantum` (> 0); `replace` only | the value rounded to a multiple of `quantum`, a tie to the even one |
| `clip` | `minimum` ≤ `maximum`; `replace` only | the value held within the two |
| `backlash` | `width` (> 0); `process_output` with `replace` only | the output with play of `width` |
| `dropout` | `rate_per_s` (≥ 0), `duration_s` or `duration_min_s` and `duration_max_s`, `dropout_policy`, `replacement_value`; `measurement` with `replace` only | during a dropout, `hold_last` keeps the last measurement, `replace` gives `replacement_value` and `fault` faults the plant |

An entry takes the keys of its generator's row and no key of another generator:
`standard_deviation` on `uniform_white`, or `amplitude` on `constant`, refuses
the file and names the plant, the entry, the key and the generator.

#### `[plants.validity]`

The ranges in which the plant's model holds, in model units. A value outside
one faults the plant and undoes its step; the ranges are evidence for the
simulation, not a safety interlock. Each minimum comes with its maximum: one
finite number per channel, the minimum not above the maximum.

| Key | Type | Notes |
| --- | --- | --- |
| `input_minimum`, `input_maximum` | array of floats | One per command: the input after `input_scale`, the actuator and any `process_input` uncertainty. The actuator's start must lie inside. |
| `state_minimum`, `state_maximum` | array of floats | One per state, after each step and any `state` uncertainty; `initial_state` must lie inside. |
| `output_minimum`, `output_maximum` | array of floats | One per feedback target, after any `process_output` uncertainty and before sensor bias, `measurement` uncertainty and `output_scale`. |
| `out_of_range` | string | Only `fault`, the default. |

### `[[plant_events]]`

Plant events change one plant at a set simulation time. An event acts before
the first plant step that ends at or after its time: with a step of 100 ms,
`at_ms = 50` acts on the step from 0 to 100 ms. Events at the same time act in
file order.

| Key | Type | Required | Notes |
| --- | --- | --- | --- |
| `at_ms` | integer | yes | Simulation time of the event. |
| `plant` | string | yes | The `id` of an enabled plant. |
| `kind` | string | yes | `set_state`, `add_state`, `set_parameter`, `set_sensor_bias`, `stick_actuator`, `release_actuator` or `reset_plant`. |
| `channel` | integer | per kind | The state (`set_state`, `add_state`) or measurement (`set_sensor_bias`), from `0`. |
| `value` | float | per kind | The new value, or the amount that `add_state` adds; for `set_state`, `add_state`, `set_parameter` and `set_sensor_bias`. |
| `parameter` | string | per kind | For `set_parameter`: a single-number parameter of the plant's model, such as `gain`, or one element of a state-space matrix, such as `a[0,1]` (row 0, column 1, counted from 0, no spaces). |

`stick_actuator` and `release_actuator` need a plant with one command.
`set_sensor_bias` adds its value to the model's output, in model units, after
`[plants.validity]` has checked it and before measurement effects and
`output_scale`. A `set_parameter` value outside the range that the model
gives the parameter, such as a `time_constant_s` of 0, refuses the file, with
the plant, the event's time, the parameter and its range.
`reset_plant` restores the plant's initial state, actuator, delays and random
streams and undoes its earlier `set_parameter` and `set_sensor_bias` events,
but not the simulation time.

### `[[couplings]]`

Couplings copy or transform one I/O point into another after a delay.

| Key | Type | Required | Notes |
| --- | --- | --- | --- |
| `source` | IEC address | yes | Source output address, `%Q`. |
| `target` | IEC address | yes | Target input address, `%I`. |
| `threshold` | float | no | Optional finite decision threshold; NaN and infinities are rejected. With it, `source >= threshold` writes `on_true`, a lower value `on_false`. Without it, a source value that does not fit the target, such as 256 for a byte, faults the runtime. |
| `delay_ms` | integer | no | Delay before the effect is applied; default `0`. |
| `on_true` | string | no | Value written when `source >= threshold`; needs `threshold`. |
| `on_false` | string | no | Value written when `source < threshold`; needs `threshold`. Without a threshold, the source's value is copied to the target, a bit by zero or nonzero. |

### `[[disturbances]]`

Disturbances schedule explicit events on the simulated plant.

| Key | Type | Required | Notes |
| --- | --- | --- | --- |
| `at_ms` | integer | yes | Simulation time when the event fires. Events at the same time fire in file order. |
| `kind` | string | no | `set` (default) or `fault`, in upper or lower case. |
| `target` | IEC address | for `set` | Input address, `%I`, written by the disturbance. |
| `value` | string | for `set` | Typed value to write. |
| `message` | string | no | Fault text injected into the runtime; default `simulated fault injection`. |

### `[physics]`

Physics runs deterministic virtual plant motion behind `SimulationController`.
Only the in-tree Rapier backend is supported. The joints advance with simulation
time in fixed steps of `step_ms`, as the plants do: each scan takes every whole
step of the simulation time since the previous scan and keeps the rest for the
next one, so a joint turns at its velocity whatever the scan interval, and a
`time_scale` above 1 speeds it up. More steps after one scan than
`max_plant_substeps_per_cycle` are a simulation fault.

| Key | Type | Default | Notes |
| --- | --- | --- | --- |
| `enabled` | bool | `true` when `[physics]` exists | Enables physics stepping. |
| `backend` | string | `in_tree_rapier` | Only `in_tree_rapier` is supported. |
| `step_ms` | integer | `10` | Simulation time of one physics step; at least `1`. |
| `encoder_counts_per_radian` | float | `1000.0` | Default encoder scale for joints. |

### `[[physics.joints]]`

Joints read PLC outputs after a scan and queue encoder feedback for the next
pre-cycle input write. Encoder feedback must use a word input such as `%IW0`;
`%I0.0` is a bit address and is not valid for encoder values.

| Key | Type | Required | Notes |
| --- | --- | --- | --- |
| `id` | string | yes | Stable joint identifier, unique among the joints. |
| `kind` | string | yes | Only `revolute` is supported. |
| `enable_source` | IEC address | yes | PLC output bit, for example `%QX0.0`. |
| `feedback_target` | IEC address | yes | PLC input word, for example `%IW0`, written on each scan in which the joint is enabled. |
| `velocity_rad_per_s` | float | no | Joint velocity while enabled, in radians per second of simulation time; default `0.0`. |
| `lower_rad` | float | no | Lower angle clamp; default `0.0`. |
| `upper_rad` | float | no | Upper angle clamp; default a quarter turn, π/2 ≈ `1.5708`. |
| `encoder_counts_per_radian` | float | no | Per-joint encoder scale override; default the `[physics]` value. |

A joint's feedback target cannot overlap a coupling target or another joint's
feedback target, nor, while physics is enabled, a plant's feedback target.
Couplings may still stack on the same target.

## Typical Use Cases

- loop an output back into an input with realistic delay
- inject sensor dropouts or spikes on a schedule
- derive encoder feedback from deterministic physics
- accelerate time for repeated commissioning scenarios
- make CI or tutorial demos reproducible

## Related

- [Simulation Workflow](../../operate/simulation.md)
- [Simulation plant-model specification](https://github.com/johannesPettersson80/trust-platform/blob/main/docs/specs/46-simulation-plant-models.md)
- [Create A New Project](../../start/create-new-project.md)
