# truST PLC I/O Binding Guide

This guide explains how to map hardware I/O to Structured Text variables using the Web UI
or `io.toml` and IEC addresses (`%IX`, `%QX`, `%MX`).

Tip: The Web UI supports driver selection, GPIO pin mapping, Modbus/TCP settings,
and safe‑state outputs under **I/O → I/O configuration** (no manual file editing needed).

## 1) Addressing Basics

Use IEC-style addresses in ST:
```
VAR_GLOBAL
  InSignal AT %IX0.0 : BOOL;
  OutSignal AT %QX0.0 : BOOL;
END_VAR
```

- `%I` = input, `%Q` = output, `%M` = memory
- `X` = bit address (use for GPIO and discrete I/O)

Marker (`%M`) address variants:

- `%MX<byte>.<bit>` (bit, BOOL), example: `%MX0.7`
- `%MB<byte>` (byte), example: `%MB12`
- `%MW<byte>` (word), example: `%MW50`
- `%MD<byte>` (double word), example: `%MD200`
- `%ML<byte>` (long word), example: `%ML8`
- `%M*` (wildcard, completed by `VAR_CONFIG`, see "Addresses in function blocks")

The number of a byte, word, double word or long word address is its first byte, in `%I` and
`%Q` too: `%MW50` takes bytes 50 and 51, so `%MW51` shares byte 51 with it, and `%IW0` holds
`%IX0.0` to `%IX1.7`. Give each located variable bytes of its own, such as `%IW2` for a word next
to bits of byte 0: writing one of two that overlap changes the other, and the compiler warns
about them (W017).

Runtime cycle semantics for `%M` bindings:

- Cycle start: `%M` process image is read into bound variables.
- Cycle end: bound variable values are written back to `%M` process image.

### Variables that share an address

Two variables whose addresses overlap hold one value in the bits that they share. What the
program writes to one of them, the next statement reads in the other, in every program and
function block:

```iecst
PROGRAM Main
VAR
  Status AT %QW4 : WORD;
  Fault AT %QX4.3 : BOOL;
  FaultSeen : BOOL;
END_VAR
Status := 16#0009;     // bits 0 and 3: Fault is TRUE from here on
FaultSeen := Fault;    // TRUE
Fault := FALSE;        // clears bit 3 alone: Status is 16#0001
END_PROGRAM
```

The compiler warns about such variables all the same (W017), because an overlap is often a
mistyped address.

### Addresses in function blocks

A variable that a function block declares at a complete address, such as `AT %QX0.1`, lies there
in every instance of the block. To give each instance an address of its own, leave the address
open with `*` and complete it in `VAR_CONFIG`, one line for each instance:

```iecst
FUNCTION_BLOCK Lamp
VAR_INPUT
  Command : BOOL;
END_VAR
VAR
  Lit AT %Q* : BOOL;
END_VAR
Lit := Command;
END_FUNCTION_BLOCK

PROGRAM Main
VAR
  Lamps : ARRAY[1..2] OF Lamp;
END_VAR
Lamps[1](Command := FALSE);
Lamps[2](Command := TRUE);
END_PROGRAM

CONFIGURATION Plant
RESOURCE Station ON PLC
  TASK Fast (INTERVAL := T#10ms, PRIORITY := 1);
  PROGRAM P1 WITH Fast : Main;
END_RESOURCE
VAR_CONFIG
  P1.Lamps[1].Lit AT %QX0.1 : BOOL;
  P1.Lamps[2].Lit AT %QX0.2 : BOOL;
END_VAR
END_CONFIGURATION
```

A path begins with the program instance, here `P1`, or with the name of a global variable. The
function block, the program and the configuration may stand in different files. The build stops
at an instance that no line completes, and names it.

## 2) io.toml Structure (v1)

Single-driver form (legacy + still supported):
```
[io]
driver = "simulated"
params = {}
```

Multi-driver form (composed drivers, executed in order):
```
[io]
drivers = [
  { name = "modbus-tcp", params = { address = "192.168.0.10:502", unit_id = 1, input_start = 0, output_start = 0, timeout_ms = 500, on_error = "fault" } },
  { name = "mqtt", params = { broker = "192.168.0.20:1883", topic_in = "line/in", topic_out = "line/out", reconnect_ms = 500, keep_alive_s = 5, allow_insecure_remote = true } }
]
```

Rule:

- Use either `io.driver` + `io.params` or `io.drivers` (do not mix both in one file).

Optional safe state outputs:
```
[[io.safe_state]]
address = "%QX0.0"
value = "FALSE"
```

If `io.toml` is missing, the runtime uses system IO config:

- Linux/macOS: `/etc/trust/io.toml`
- Windows: `C:\\ProgramData\\truST\\io.toml`

## 3) GPIO Example (Raspberry Pi)

```
[io]
driver = "gpio"

[io.params]
backend = "sysfs"
inputs = [
  { address = "%IX0.0", line = 17, debounce_ms = 5 }
]
outputs = [
  { address = "%QX0.0", line = 27, initial = false }
]

[[io.safe_state]]
address = "%QX0.0"
value = "FALSE"
```

## 4) Loopback (Local Testing)

```
[io]
driver = "loopback"
params = {}
```

This copies outputs to inputs for local testing without hardware.

## 5) Modbus/TCP Example

```
[io]
driver = "modbus-tcp"

[io.params]
address = "192.168.0.10:502"
unit_id = 1
input_start = 0
output_start = 0
input_function = "read_input_registers"
output_function = "write_multiple_registers"
timeout_ms = 500
on_error = "fault"
```

`input_function` is optional and defaults to `read_input_registers` (FC04).
Supported explicit input functions are `read_coils` (FC01),
`read_discrete_inputs` (FC02), `read_holding_registers` (FC03), and
`read_input_registers` (FC04). `output_function` is optional and defaults to
`write_multiple_registers` (FC16). Supported explicit output functions are
`write_single_coil` (FC05), `write_single_register` (FC06),
`write_multiple_coils` (FC15), and `write_multiple_registers` (FC16). Coil
payloads use Modbus bit packing with bit 0 in the least-significant bit of the
first process-image byte.

For device maps that are not one contiguous raw block, add explicit point maps:

```toml
[[io.params.input_points]]
image_offset = 0
image_bit = 0
address = 10
function = "read_coils"
data_type = "bool"

[[io.params.input_points]]
image_offset = 2
address = 100
function = "read_holding_registers"
data_type = "u32"
scale = 0.1
offset = -40.0
byte_order = "big"
word_order = "little"

[[io.params.output_points]]
image_offset = 8
address = 200
function = "write_single_register"
data_type = "u16"
scale = 1.0
offset = 0.0
```

Point maps support `bool`, `u16`, `i16`, `u32`, `i32`, and `f32`. `scale` and
`offset` convert input raw values as `engineering = raw * scale + offset`; output
writes invert that formula. `byte_order` and `word_order` describe the Modbus
wire/register layout. Numeric process-image bytes remain little-endian so
`%IW`/`%ID` bindings read them consistently inside the runtime.

## 6) MQTT Example

```
[io]
driver = "mqtt"

[io.params]
broker = "192.168.0.20:1883"
topic_in = "line/in"
topic_out = "line/out"
reconnect_ms = 500
keep_alive_s = 5
allow_insecure_remote = true
```

Without a point map, `topic_in` payload bytes are copied directly into `%I` and
`%Q` bytes are published directly to `topic_out`. For typed point topics, add
explicit MQTT point maps:

MQTT can also resolve named program-instance variables into typed point maps at
runtime startup. This avoids adding a `VAR_CONFIG` address solely for MQTT:

```toml
[[io.params.mappings]]
tag = "MainInstance.Green"
topic = "traffic/north/green"
direction = "write"
```

Mapping direction is relative to the PLC. `write` means PLC to broker, while
`read` means broker to PLC. Output-only mappings do not subscribe to the raw
default `trust/io/in` topic. Tag mapping currently supports direct scalar
variables on configured program instances; use explicit `input_points` or
`output_points` for nested values, arrays, custom payload settings, or
Sparkplug metric metadata.

```toml
[[io.params.input_points]]
topic = "line/in/ready"
image_offset = 0
image_bit = 0
data_type = "bool"
payload_format = "json"

[[io.params.input_points]]
topic = "line/in/temperature"
image_offset = 2
data_type = "i16"
payload_format = "text"
scale = 0.1
offset = -40.0

[[io.params.output_points]]
topic = "line/out/speed"
image_offset = 4
data_type = "u16"
payload_format = "json"
scale = 0.5
offset = 0.0
```

MQTT point maps support `bool`, `u16`, `i16`, `u32`, `i32`, and `f32`.
`payload_format` defaults to `text` and may be `text`, `json`, `binary_le`, or
`binary_be`. Numeric process-image bytes remain little-endian; binary MQTT
payload endianness describes the MQTT payload only.

For Sparkplug B outbound node metrics, keep typed `output_points` and add a
Sparkplug profile:

```toml
[io.params.sparkplug]
enabled = true
namespace = "spBv1.0"
spec_version = "3.0.0"
group_id = "trust-line"
edge_node_id = "runtime-a"

[[io.params.output_points]]
topic = "legacy/out/speed"
metric_name = "drive/speed"
image_offset = 4
data_type = "u16"
payload_format = "json"
scale = 0.5
offset = 0.0
```

This profile publishes NBIRTH on connect, configures NDEATH as the MQTT last
will, and publishes NDATA from typed output points. It is outbound node metrics
only: Sparkplug commands, device-level DBIRTH/DDATA topics, aliases, templates,
and store-and-forward are separate future slices.

## 7) Transport Gating Notes (Critical)

EtherCAT hardware transport (non-`mock` adapter):

- requires build feature `ethercat-wire`
- supported on unix targets only in this build
- `adapter = "mock"` remains valid for deterministic local/CI validation

OPC UA wire server:

- requires build feature `opcua-wire`
- if `[runtime.opcua].enabled = true` without `opcua-wire`, runtime startup fails with a feature-disabled error
- when enabled, configure either:
  - `allow_anonymous = true` (local commissioning only), or
  - `allow_anonymous = false` plus both `username` and `password`

Communication examples with step-by-step commissioning flow:

- `examples/communication/modbus_tcp/README.md`
- `examples/communication/mqtt/README.md`
- `examples/communication/opcua/README.md`
- `examples/communication/ethercat/README.md`
- `examples/communication/ethercat_field_validated_es/README.md`
- `examples/communication/gpio/README.md`
- `examples/communication/multi_driver/README.md`

## 8) Validate + Inspect

EtherCAT backend details (module chain profile, diagnostics, and hardware setup):
`docs/guides/ETHERCAT_BACKEND_V1.md`.

Validate a project folder:
```
trust-runtime validate --project <project-folder>
```

Read current I/O snapshot:
```
trust-runtime ctl --project <project-folder> io-read
```

Write output (for testing):
```
trust-runtime ctl --project <project-folder> io-write %QX0.0 TRUE
```
