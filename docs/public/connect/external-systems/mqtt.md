# MQTT

## Good fit vs bad fit

| Good fit | Bad fit |
| --- | --- |
| brokered fan-out and pub/sub | strict register-oriented device control |
| remote telemetry and event distribution | hard real-time same-host coordination |
| systems with existing broker ACL/TLS policy | cases where a direct device protocol already exists |

## First things to decide

- what broker boundary is authoritative?
- what topic names represent input and output clearly?
- are messages raw process-image bytes or typed scalar point topics?
- what reconnect/keep-alive policy is acceptable?
- what TLS/auth requirements apply in this network?

Success means the broker boundary, topic directions, payload format, reconnect
policy, and TLS/auth requirements are explicit before messages are trusted as
plant state.

The default profile is a raw byte bridge: `topic_in` payload bytes are copied
into `%I`, and `%Q` bytes are published to `topic_out`. Use `input_points` and
`output_points` when MQTT topics carry typed scalar values instead. Each point
names the topic, process-image byte offset, optional bit for `bool`, data type
(`bool`, `u16`, `i16`, `u32`, `i32`, or `f32`), payload format (`text`, `json`,
`binary_le`, or `binary_be`), and optional `scale`/`offset`. Scaling converts
input raw values as `engineering = raw * scale + offset`; output writes invert
that formula before publishing.

## Map program variables to topics

A mapping connects a variable of a program instance to a topic, with no I/O
address in the project:

```toml
[io]
driver = "mqtt"

[io.params]
broker = "127.0.0.1:1883"

[[io.params.mappings]]
tag = "MainInstance.Speed"
topic = "line/speed/setpoint"
direction = "read"

[[io.params.mappings]]
tag = "MainInstance.Running"
topic = "line/running"
direction = "write"
```

The direction is the PLC's: `read` sets the variable from the topic's messages,
and `write` publishes the variable's value, both as text (`250`, `true`). The
variable is a `BOOL`, `INT`, `UINT`, `WORD`, `DINT`, `UDINT`, `DWORD` or `REAL`,
a subrange of one of them, or an enumeration of 16 or 32 bits, whose messages
carry the member's number.

- **Before the first message** a variable keeps its own value, such as the 100
  of `Speed : INT := 100;`. Its first message replaces it.
- **A number that the variable cannot hold**, such as 25 for an `INT (5..20)` or
  a number that the enumeration does not declare, is a payload that does not
  convert: `on_error` decides what follows, and the program never gets it. Under
  `warn` the variable keeps its last value, and the driver's health names the
  topic and the reason.
- **Several `read` mappings of one variable** are allowed. Of one driver the
  newest message counts, whichever topic it came from. Of two drivers, such as a
  main and a standby broker, the later one in `io.toml` gives the value once it
  has a message, and the runtime reports the two at its start with the event
  `io_inputs_overlap`.
- **Other drivers of the project**, such as Modbus/TCP or `loopback`, exchange
  the program's `%I` and `%Q` addresses and never a mapped variable that has none.
- **A constant** cannot be mapped with `read`: the runtime refuses to start.
- **A fault or a stop** publishes the configured safe values. A `write` variable
  that the safe state does not name keeps the value of the last completed cycle.
- **An online change** keeps the session and goes on with the changed program's
  variables. A change without a mapped variable, or with a type that MQTT does not
  carry, is refused; see
  [When the change breaks a link](../../operate/compile-validate-reload.md#when-the-change-breaks-a-link).

The example `examples/communication/mqtt_traffic_light` publishes three lamps this
way, step by step.

This typed scalar map is intentionally separate from Sparkplug B. For Sparkplug
B outbound node metrics, set `[io.params.sparkplug]` with `enabled = true`,
`namespace = "spBv1.0"`, `spec_version = "3.0.0"`, `group_id`, and
`edge_node_id`, then define typed `output_points` with stable `metric_name`
values. The runtime publishes NBIRTH on connect, configures NDEATH as the MQTT
last will, and publishes NDATA payloads from typed output points using the Tahu
scalar protobuf wire shape.

Sparkplug support is intentionally bounded today: outbound node metrics only.
Commands, device-level DBIRTH/DDATA topics, aliases, templates, and
store-and-forward are not part of this profile.

At runtime, MQTT exchange is worker-backed. Scan-cycle reads copy the newest
message the worker received; while the broker is connected an input keeps the
value of its last message until a new one comes, unless `stale_after_ms` limits
its age. A lost session, a stale input and a payload that does not convert
return the configured `on_error` policy result. A payload that does not convert
changes nothing, and the other messages of the same scan count as usual. Scan-cycle writes hand off the
latest desired output without waiting for broker readiness or publish
latency. The MQTT worker owns broker connect/poll/publish,
reconnect backoff, Sparkplug birth/data publishing, and stale/degraded health
reporting through the normal driver status surface.

## Example and commissioning guide

--8<-- "examples/communication/mqtt/README.md:3"

## A broker without encryption

Many brokers in a plant are not encrypted. When such a broker is on another computer, truST asks before it
saves the connection, because others on the network can read its values and its password. Choose **Continue
without encryption**, or turn on **Encrypt** when the broker offers it. In `io.toml` the answer is
`allow_insecure_remote = true`.

**Encrypt** needs the certificate that proves who the broker is: copy the broker's CA certificate, a PEM file,
to the runtime's computer and enter its path as **CA certificate**. In `io.toml` these are `tls = true` and
`tls_ca_path`.

## Common MQTT gotchas

- using the same topic for `topic_in` and `topic_out`
- unclear ACL direction between publish and subscribe
- mixing raw byte topics and typed point topics without documenting which
  profile owns the process image
- enabling Sparkplug without stable `group_id`, `edge_node_id`, and
  `metric_name` values
- using binary MQTT payload endianness as if it changed `%IW`/`%ID`
  process-image byte order
- testing only against a local open broker and skipping production auth/TLS
- forgetting safe-state behavior for output-critical projects

## Related

- [I/O binding](../devices-and-fieldbus/io-binding.md)
- [Protocol Matrix](../protocol-matrix.md)
