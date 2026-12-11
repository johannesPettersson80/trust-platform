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
| `seed` | integer or `"random"` | `0` | Replay seed. `"random"` resolves to an exposed concrete OS-derived integer. |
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

The complete field tables, model equations, actuator ordering, uncertainty
generators, random algorithm, plant events, validation rules, and numeric
conformance oracles are normative in
[Simulation plant models](https://github.com/johannesPettersson80/trust-platform/blob/main/docs/specs/46-simulation-plant-models.md).

For normal interactive authoring, use **truST: Open Devices & Connections**, add a
**Simulated plant** to a runtime, and edit the same fields in Plant Properties.
See the [simulation-first workflow](https://github.com/johannesPettersson80/trust-platform/blob/main/docs/guides/PLC_SIMULATION_WORKFLOW.md)
for the Tank example, model field summary, restart behavior, and safety limits.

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
Only the in-tree Rapier backend is supported.

| Key | Type | Default | Notes |
| --- | --- | --- | --- |
| `enabled` | bool | `true` when `[physics]` exists | Enables physics stepping. |
| `backend` | string | `in_tree_rapier` | Only `in_tree_rapier` is supported. |
| `step_ms` | integer | `10` | How far the joints advance on each scan, whatever the time between scans; at least `1`. |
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
| `velocity_rad_per_s` | float | no | Joint velocity while enabled: each scan turns the joint by this times `step_ms`; default `0.0`. |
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
