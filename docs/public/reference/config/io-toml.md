# `io.toml`

`io.toml` defines which I/O backend a project uses and which outputs must be
driven to a safe value on fault/watchdog handling.

Unknown fields are rejected. In VS Code, the open file shows what the runtime
refuses in it as an error while you type ([Editing them in VS Code](index.md#editing-them-in-vs-code)).

The Web IDE's Hardware and Settings tabs write this file for you, as Devices &
Connections in VS Code does. Their saves leave out a driver's empty optional
fields, such as an MQTT driver's empty client identifier, user name and
password (an empty password beside a user name stays, and so does an empty
client identifier that the file already holds), and check each enabled driver
by its own rules. A save that a rule refuses writes nothing and shows the
driver's message, which names the driver first, such as
`mqtt: keep_alive_s: …`. A Web IDE save does not open the files that a driver
names, such as an MQTT driver's certificates: `trust-runtime validate` and the
runtime's start read them where the runtime runs.

The Hardware tab's canvas changes the file in place: a change of a module's
field, a module that you add or remove, and a preset change only their driver,
and every other line and comment stays. A module that you add starts with the
values that `trust-runtime comm schema` gives a new connection, as Devices &
Connections shows one; the runtime's own `gpio`, `simulated` or `loopback`
driver is added once. Removing a module removes its driver, with every module
that shows it, and removing the last driver leaves the `loopback` driver, since
the file needs one.

## Two Supported Shapes

### `[io]`

| Key | Type | Required | Notes |
| --- | --- | --- | --- |
| `driver` | string | single-driver form | Use one built-in driver name plus `[io.params]`. |
| `params` | table | single-driver form | Driver-specific configuration for `driver`. |
| `drivers` | array of tables | multi-driver form | Compose multiple named drivers in one runtime. |

### Single-driver form

```toml
[io]
driver = "loopback"
params = {}
```

### Multi-driver form

```toml
[io]
drivers = [
  { name = "modbus-tcp", params = { address = "127.0.0.1:1502", unit_id = 1, input_start = 0, output_start = 0, timeout_ms = 500, on_error = "fault" } },
  { name = "mqtt", params = { broker = "127.0.0.1:1883", topic_in = "trust/examples/in", topic_out = "trust/examples/out", reconnect_ms = 500, keep_alive_s = 5, allow_insecure_remote = false } }
]
```

Each entry takes `name`, `params` and, optionally, `enabled`. An entry with
`enabled = false` stays in the file, but the runtime does not start that
driver, and neither its start nor `trust-runtime validate` checks the driver's
parameters. **Turn off** in Devices & Connections writes it, and **Turn on**
turns the driver back on; an edit from the command line,
`trust-runtime comm apply --action edit`, keeps it disabled. A save from the Web
IDE's Settings tab, or of a module's settings or an MQTT, Modbus/TCP or EtherCAT
link on its Hardware tab, keeps each driver's `enabled`, in a runtime's IDE and
in the standalone IDE (`trust-runtime ide serve`), also where the save names the
driver by another of its names, such as `mqtt` for a stored `mqtt-tcp`. An entry
without `enabled` is enabled:

```toml
[[io.drivers]]
name = "modbus-tcp"
enabled = false
params = { address = "192.168.10.5:502", unit_id = 3 }
```

Selection rules:

| Condition | Requirement |
| --- | --- |
| single-driver file | use `io.driver` plus `io.params` |
| multi-driver file | use `io.drivers` only |
| mixed forms | invalid |
| empty config | invalid unless you intentionally choose `driver = "none"` |

Removing the final project driver through communication authoring retains
`io.toml` as an explicit no-driver project configuration:

```toml
[io]
driver = "none"
params = {}
safe_state = [{ address = "%QX0.0", value = "FALSE" }]
```

This preserves safe-state policy and prevents the project from implicitly
falling back to machine-wide system I/O. Adding a driver later replaces the
`none` sentinel while retaining safe-state entries and project comments outside
rewritten driver/safe-state items.

## Built-in Driver Names

| Driver | Purpose |
| --- | --- |
| `analog` | analog inputs and outputs in millivolts (a chip's ADC, Linux IIO) |
| `can` | CAN frames to and from the process image (a chip's CAN controller, Linux SocketCAN) |
| `counter` | pulse and encoder counters (a chip's counters, the Linux counter subsystem) |
| `ethercat` | EtherCAT master / mock adapter workflows |
| `gpio` | direct GPIO-backed I/O |
| `loopback` | feed outputs back into inputs locally |
| `modbus-tcp` | Modbus TCP client I/O |
| `mqtt` | MQTT topic-backed I/O |
| `pwm` | PWM outputs with a duty in hundredths of a percent (a chip's PWM, Linux sysfs PWM) |
| `simulated` | runtime without physical hardware |

Accepted aliases also include:

| Alias | Canonical driver |
| --- | --- |
| `sim`, `noop` | `simulated` |
| `modbus_tcp` | `modbus-tcp` |
| `mqtt-tcp` | `mqtt` |
| `ether-cat`, `ecat` | `ethercat` |

## Driver Patterns

### `simulated`

```toml
[io]
driver = "simulated"
params = {}
```

Choose this driver when you want runtime execution without physical hardware.

### `loopback`

```toml
[io]
driver = "loopback"
params = {}
```

Use this for first-project validation when you want outputs reflected back
locally.

### `gpio`

```toml
[io]
driver = "gpio"

[io.params]
backend = "sysfs"
inputs = [{ address = "%IX0.0", line = 17, debounce_ms = 5 }]
outputs = [{ address = "%QX0.0", line = 27, initial = false }]
```

### `modbus-tcp`

```toml
[io]
driver = "modbus-tcp"

[io.params]
address = "127.0.0.1:1502"
unit_id = 1
input_start = 0
output_start = 0
timeout_ms = 500
on_error = "fault"
```

### `mqtt`

```toml
[io]
driver = "mqtt"

[io.params]
broker = "127.0.0.1:1883"
topic_in = "trust/examples/mqtt/in"
topic_out = "trust/examples/mqtt/out"
reconnect_ms = 500
keep_alive_s = 5
allow_insecure_remote = false
```

While the broker is connected, an input keeps the value of its last message
until a new message comes, however long that takes: topics usually publish when
a value changes. `stale_after_ms` (in milliseconds, 0 by default: no limit)
makes an input stale when its last message, or its subscription before the
first message, is older; use it for a topic that publishes cyclically, such as
a heartbeat. A
stale input, a lost or refused session and a payload that does not convert
follow `on_error` (`fault` by default, `warn` or `ignore`).

`mappings` connects variables of the program to topics of their own, without an
I/O address:

```toml
[[io.params.mappings]]
tag = "MainInstance.Speed"
topic = "line/speed/setpoint"
direction = "read"
```

| Key | Value |
|---|---|
| `tag` | The variable with its program instance, `Instance.Variable`: a `BOOL`, `INT`, `UINT`, `WORD`, `DINT`, `UDINT`, `DWORD` or `REAL`, a subrange of one of them, or an enumeration of 16 or 32 bits |
| `topic` | The topic of this variable alone, without the wildcards `+` and `#` |
| `direction` | `read`: the topic's messages set the variable, which is no constant. `write`: the runtime publishes the variable |

A file with `mappings`, even an empty list, turns `topic_in` and `topic_out` off:
the driver no longer copies the process image as bytes. A runtime on a computer
carries mappings out; a chip refuses them. How the values behave before the first
message, out of range and at an online change is in
[Map program variables to topics](../../connect/external-systems/mqtt.md#map-program-variables-to-topics).

A broker that requires a login takes `username` and `password`, which are given
together: the user name is a non-empty text without U+0000, and each is at most
65,535 bytes. A broker that takes a user name alone gets `password = ""`, and a
broker without a login takes neither key. Without `client_id`
the runtime names its session itself (`trust-runtime-<process id>` on a
computer); an empty `client_id` written in the file asks the broker to assign
one, which a broker may refuse (MQTT 3.1.1, MQTT-3.1.3-6). A save from the
Hardware or Settings tab, or from Devices & Connections, keeps that empty
`client_id`, and writes none for an empty client identifier where the file has
none.

Remote plaintext brokers are rejected unless `allow_insecure_remote = true` is
set explicitly for a test or development exception. Production remote brokers
should use TLS:

```toml
[io]
driver = "mqtt"

[io.params]
broker = "mqtts://mqtt.example.test:8883"
topic_in = "trust/site-a/in"
topic_out = "trust/site-a/out"
reconnect_ms = 500
keep_alive_s = 5
tls = true
tls_ca_path = "/etc/trust/certs/mqtt-ca.pem"
tls_client_cert_path = "/etc/trust/certs/runtime-client.pem"
tls_client_key_path = "/etc/trust/private/runtime-client-key.pem"
tls_alpn = ["mqtt"]
```

A relative path of these files starts in the project folder:
`tls_ca_path = "certs/mqtt-ca.pem"` is the file `certs/mqtt-ca.pem` of the
project.

MQTT TLS uses the broker host name as the TLS server name/SNI value, so the
broker's certificate must name that host: a DNS name, or an IP address among its
IP addresses. The runtime trusts only the certificates in `tls_ca_path`, every
one the file holds, not the computer's trusted certificates, and it speaks TLS
1.2 and 1.3, the same on Windows, macOS and Linux. Over TLS 1.2 the broker must
offer an ECDHE cipher suite with AES-GCM or ChaCha20-Poly1305; CBC suites and RSA
key exchange are not offered.

`tls_client_cert_path` and `tls_client_key_path` must be provided together when
mutual TLS is required. The certificate file holds the client's certificate in
PEM, then any intermediate certificates; the key file holds its private key in
PEM, as PKCS#8, PKCS#1 (RSA) or SEC1 (EC). The runtime refuses the configuration
when the key does not belong to the certificate, and keeps the key in its own
memory.

### `ethercat`

```toml
[io]
driver = "ethercat"

[io.params]
adapter = "mock"
timeout_ms = 250
cycle_warn_ms = 5
on_error = "fault"
mock_inputs = ["01", "00"]

[[io.params.modules]]
model = "EK1100"
slot = 0

[[io.params.modules]]
model = "EL2008"
slot = 1
channels = 8
```

Use `adapter = "mock"` for deterministic local validation. Real adapters need
the appropriate wire feature and supported host platform.

## Safe-state Outputs

Safe-state entries are optional but strongly recommended:

```toml
[[io.safe_state]]
address = "%QX0.0"
value = "FALSE"
```

### `[[io.safe_state]]`

| Key | Type | Required | Notes |
| --- | --- | --- | --- |
| `address` | IEC output address | yes | Uses `%Q...` addressing. |
| `value` | string | yes | Parsed as a typed value for the target output. |

A stop or a fault writes these values into the output image and hands it to
every driver; an output without an entry keeps the last value the program wrote,
and without any entry a stop or a fault writes nothing. A driver that sends its
outputs at periods of its own, the `can` driver, sends all of them at once and
then keeps sending them at their periods while the runtime stays stopped or
faulted. A device whose link the program switched off (`Enable` FALSE at its
`Comm.Link`) gets the outputs that it took last with these values over them, not
those that the program set while the link was off.

## Validation Rules

| Condition | Requirement |
| --- | --- |
| `io.drivers[*].name` | must not be empty |
| driver `params` | must be a TOML table |
| `io.safe_state[*].address` | must be one output address, `%Q`: an input (`%I`), a memory address (`%M`), a wildcard (`%Q*`), a hierarchical address (`%QX1.2.3`) or an address past the largest output image is refused |
| `io.safe_state[*].value` | must match the output type |

Numeric safe-state values must fit the addressed output width exactly: BYTE is
`0..255`, WORD is `0..65535`, DWORD is `0..4294967295`, and LWORD is the full
unsigned 64-bit range. Out-of-range values are rejected rather than wrapped or
clamped.

## Related

- [I/O Binding Guide](../../connect/devices-and-fieldbus/io-binding.md)
- [Driver Matrix](../../connect/devices-and-fieldbus/driver-matrix.md)
- [EtherCAT](../../connect/devices-and-fieldbus/ethercat.md)
