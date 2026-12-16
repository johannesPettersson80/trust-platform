# `runtime.toml` Retain, Watchdog, And Fault Configuration

`runtime.toml` defines how one truST runtime instance executes, exposes control
surfaces, and participates in discovery, mesh, and runtime-cloud workflows.

Unknown fields are rejected. The file is validated by the same schema path used
by `trust-runtime validate`, the browser IDE, and runtime startup. In VS Code,
the open file shows what the runtime refuses in it as an error while you type
([Editing them in VS Code](index.md#editing-them-in-vs-code)).

This is the main reference for runtime retain policy, watchdog settings, and
runtime fault policy.

## Minimal Example

```toml
[bundle]
version = 1

[resource]
name = "main"
cycle_interval_ms = 100

[runtime.control]
mode = "production"

[runtime.log]
level = "info"

[runtime.retain]
mode = "none"
save_interval_ms = 1000

[runtime.watchdog]
enabled = false
timeout_ms = 5000
action = "halt"

[runtime.fault]
policy = "halt"
```

## Core Sections

### `[bundle]`

| Key | Type | Required | Notes |
| --- | --- | --- | --- |
| `version` | integer | yes | Must currently be `1`. |

### `[resource]`

| Key | Type | Required | Notes |
| --- | --- | --- | --- |
| `name` | string | yes | Logical resource/runtime name. Must not be empty. |
| `cycle_interval_ms` | integer | yes | Main scan interval in milliseconds. Must be `>= 1`. |

All millisecond values converted to the runtime's signed-nanosecond duration
must also be no greater than `9223372036854` (`i64::MAX / 1_000_000`); larger
TOML integers are rejected rather than overflowing or panicking.

Documented defaults apply only when an optional field is omitted. An explicit
path, listen/connect endpoint, interface, producer path, symbol pattern, or
version entry must remain nonempty after trimming. Lists and maps reject blank
entries rather than silently dropping them, and an explicit blank scalar is
not replaced by its default.

`[[resource.tasks]]` entries are checked, but the runtime does not apply them:
the program's tasks, with their intervals, priorities and programs, come from
the `TASK` declarations of its `CONFIGURATION`. An entry that is given must
still be valid:

```toml
[[resource.tasks]]
name = "Fast"
interval_ms = 10
priority = 1
programs = ["Main"]
single = "Main"
```

Each task needs:

- `name`
- `interval_ms >= 1`
- `priority`
- at least one entry in `programs`
- optional `single`

## Runtime Sections

### `[runtime]`

| Key | Type | Required | Default | Notes |
| --- | --- | --- | --- | --- |
| `execution_backend` | string | no | none | Selects nothing: every runtime runs the compiled program image. `vm` and `native` load, so a project written before still starts; `interpreter` and any other value are refused. |

### `[runtime.control]`

| Key | Type | Required | Default | Notes |
| --- | --- | --- | --- | --- |
| `endpoint` | string | no | platform default | `unix://...` or `tcp://...`. Omit it to use the default described below. Must not be empty when set. |
| `auth_token` | string | no | none | Required for an explicit `tcp://` endpoint. Omit it with the default: on Windows the runtime then generates a token for each start. |
| `mode` | string | no | `production` | `production` or `debug`. |
| `debug_enabled` | bool | no | derived | Defaults to `true` in `debug` mode and `false` in `production`. |

#### Default control endpoint and the endpoint file

When `endpoint` is omitted, the runtime uses a default for its platform. The default never collides
with another project:

- On Unix-like systems it is `<project>/.trust-runtime/control.sock`. When that path is longer than
  the platform allows (108 bytes on Linux, 104 on macOS), or when the runtime cannot create the
  `.trust-runtime` folder (a read-only or foreign project folder), the socket is
  `trust-<hash>.sock` in a per-user runtime directory: `$XDG_RUNTIME_DIR` when it belongs to you
  and is closed to other users (mode 0700), else `trust-runtime-<uid>` in the system temporary
  directory, which the runtime creates with mode 0700 and which must pass the same checks. `<hash>`
  is the first 16 hexadecimal digits of the SHA-256 of the canonical project path.
- On Windows it is `tcp://127.0.0.1:0`: a free loopback port chosen at each start, with a token
  generated for that start.

After it binds the endpoint, the runtime writes `<project>/.trust-runtime/control.json` with the bound
endpoint and its process ID. On Unix-like systems the file has mode 0600 and also holds a token that
the runtime generated. On Windows a generated token never goes into the project folder: it is kept
in `%LOCALAPPDATA%\trust\runtimes\<hash>.json`, which only your Windows user can read. The runtime
removes its files when its process ends cleanly, on Unix-like systems its control socket too: after
Ctrl+C, SIGINT or SIGTERM, and after `ctl shutdown --exit`. A plain `ctl shutdown` stops the program
and keeps the runtime, its control endpoint and its files.

A runtime that cannot write the endpoint file still starts: the PLC program never depends on a
tooling file. It logs the warning `control_endpoint_file_unavailable`, records an event of the same
name, and `status` reports `endpoint_file` as `unavailable` with the reason.

A client resolves the endpoint in this order: an explicit `--endpoint`, the endpoint file, the
configured `endpoint`, then the platform default. An endpoint file that you cannot read, for
example one that a runtime running as root wrote, is skipped with its reason, so a configured
endpoint and token still work. If nothing listens at the endpoint from the file or at the platform
default, the client reports that the runtime is not running; it does not fall back to another
endpoint.

`trust-runtime ctl --project <dir> endpoint --json` prints the resolved endpoint, its token and its
source, so editors and scripts do not need to read the files. Every failure is printed as
`{"error":{"code":"<code>","message":"<text>"}}` with a non-zero exit:

| Code | Meaning |
| --- | --- |
| `no_project` | `--project` is missing, or the folder does not exist |
| `invalid_argument` | `--endpoint` was given |
| `invalid_config` | `runtime.toml` cannot be loaded |
| `endpoint_file_invalid` | the endpoint file is damaged or from a newer version |
| `endpoint_file_unreadable` | the endpoint file cannot be read and nothing else names an endpoint |
| `not_running` | the Windows default has no endpoint file: the runtime is not running |
| `default_unavailable` | the per-user runtime directory is not private, or the socket path is too long |

### `[runtime.log]`

| Key | Type | Required | Notes |
| --- | --- | --- | --- |
| `level` | string | yes | `error`, `warn` (`warning`), `info`, `debug`, or `trace`, case-insensitively. Empty and unknown values are rejected. |

### `[runtime.events]`

| Key | Type | Required | Default | Notes |
| --- | --- | --- | --- | --- |
| `capacity` | integer | no | 1,000 on a computer; on a chip, its chip file's default (200 on the ESP32-C6, 1,000 on the STM32U5A9) | The newest events the event store keeps, from 1 through 1,000,000. A newer event displaces the oldest. A chip refuses a value above its chip file's maximum (200 on the ESP32-C6, 1,000 on the STM32U5A9). `status` reports it as `event_capacity`. On a chip, a program whose `[runtime.control] debug_enabled` is on also keeps the debugger's buffer of stops beside its memory, one stop for each event, about 89 bytes each on the ESP32-C6 (17,860 bytes for its 200): a lower capacity leaves the program that much more memory. |

### `[runtime.trace]`

| Key | Type | Required | Default | Notes |
| --- | --- | --- | --- | --- |
| `flight_recorder` | integer | no | 0 | The cycles `n` of which the runtime always keeps the last `n` to `2n`: their records, and the program's state at the first of them, which it takes every `n` cycles. When the resource faults, it keeps those cycles, up to the faulted one, as the fault's trace. 0 keeps no flight recorder. |

The runtime reserves the flight recorder's memory when the resource starts, and again at each
restart and online change. When it cannot give that memory, the resource starts without a flight
recorder, and the event `runtime_trace_memory` names the bytes needed, and on a chip the bytes it
has. After a fault,
[`trust-runtime ctl fault-trace`](../cli/trust-runtime.md) saves the fault's trace, which
`trace.read` with `{"trace": "fault"}` reads until the next fault (specification 11 §6.8.1, "Cycle
traces"), and the runtime has also written it into the folder of its files as
`traces/fault-<UTC date and time>.trusttrace`. A simulator replays it like any cycle trace. A chip
takes `flight_recorder` from the deployment record that `trust-runtime build` writes, keeps the
fault's trace in its memory until the next fault or a reset, and gives each of the two recordings
half the memory it has for a recording ([Supported Chips](../../hardware/supported-chips.md)).

### `[runtime.identify]`

| Key | Type | Required | Default | Notes |
| --- | --- | --- | --- | --- |
| `output` | string | no | none | The output that `identify` blinks, in one of two forms. An I/O address written exactly `%QX<byte>.<bit>` in decimal without leading zeros, such as `"%QX0.7"`: one bit of the output process image, which the runtime sets in a copy of the image it hands to the I/O drivers, so an I/O driver of `io.toml` must carry that bit to the real output. A GPIO line written `gpio:<line>` in decimal, such as `"gpio:17"`: a line of the chip that the first enabled `gpio` driver names, or of `/dev/gpiochip0` without one, which the runtime requests as an output and drives directly. Spaces around the value do not matter. Another form, an empty string and an unknown key are rejected. |

A section without `output` means the runtime has no identify output, and `identify` answers
`identify_not_configured`. The program must not use the output: a project whose program binds the
bit, whose `io.toml` maps the GPIO line, or whose address lies beyond the output image is refused by
`run`, `play`, `validate`, `check` and `ide serve`, and by a restart that reloads a stopped program,
which reads this section again. Use [`trust-runtime identify`](../cli/trust-runtime.md#identify) to
blink the output; it works while the resource runs, is paused, is stopped or is faulted. An output
that `[[io.safe_state]]` gives a safe value keeps it while a stop or a fault is in force. A chip
does not read this section yet.

### `[runtime.retain]` (retain policy)

| Key | Type | Required | Default | Notes |
| --- | --- | --- | --- | --- |
| `mode` | string | yes | none | `none` or `file`. |
| `path` | string | only for `file` | none | Required when `mode = "file"`. |
| `save_interval_ms` | integer | yes | none | Must be `>= 1`. |

A function block instance in a `RETAIN` variable keeps its whole state, a library block's own
memory included: after a warm restart or a power loss a `TOF`'s running off-delay and a `TP`'s
running pulse go on, and a counter or an `R_TRIG`/`F_TRIG` whose input is TRUE counts no new edge.
Only a timer's time base starts over, so its first call after the restart adds no time
(specification 10 §4.8).

On an ESP32-C6 chip, `mode = "file"` saves the retained values into the chip's checkpoint flash, so
`path` is not used there. The chip saves at `save_interval_ms` and at stop or shutdown. A reset, and a
warm start after a stop, restore the newest complete save; a warm restart of a running program keeps
the values it holds, as on a computer. An interrupted save loses at most the save in progress. A
retained image larger than 16,300 bytes cannot be saved on the C6.

### `[runtime.watchdog]` (watchdog and fault policy)

| Key | Type | Required | Notes |
| --- | --- | --- | --- |
| `enabled` | bool | yes | Enables scan watchdog enforcement. |
| `timeout_ms` | integer | yes | Must be `>= 1`. |
| `action` | string | yes | `halt`, `safe_halt`, or `restart`. |
| `hang_action` | string | no | `fault` (default) or `abort`. Used when the watchdog is enabled and a scan thread does not return. A hang is recorded as a watchdog-timeout fault while the blocked call is still running; `fault` keeps the process serving the control plane, which then refuses `pause`, `resume`, `restart` and `bytecode reload` until the process is restarted. `abort` exits the process with status 70 right after the fault is recorded, so no destructors run and a service manager can restart it. With `enabled = false` there is no supervisor, so a hang is not detected. Changing it through `config.set` takes effect at the next start. |

### `[runtime.fault]` (fault policy)

| Key | Type | Required | Notes |
| --- | --- | --- | --- |
| `policy` | string | yes | `halt`, `safe_halt`, or `restart`. |

A halting fault (`halt` or `safe_halt`, a watchdog `halt` or `safe_halt` action, or an exhausted restart budget) leaves the resource `Faulted`. The runtime process keeps serving the control plane. `ctl restart warm` or `ctl restart cold` recovers it, and the process exits with status 1 when it stops while faulted.

## Networked / Optional Interfaces

### `[runtime.web]`

Defaults when omitted:

```toml
[runtime.web]
enabled = true
listen = "0.0.0.0:8080"
auth = "local"
tls = false
```

Accepted keys:

- `enabled`
- `listen`
- `auth = "local" | "token"`
- `tls`
- `[runtime.web.hmi]`: the users and the write policy of the runtime HMI (see
  [below](#runtimewebhmi))

`auth` decides who may use the web pages' data and the web API:

- `local`: a browser or program on the runtime's own computer is Admin without a credential when
  it opens the runtime as `localhost` or by a loopback address, for example `http://localhost:8080`
  or `http://127.0.0.1:8080`. Under any other name or address, such as the computer's host name,
  it is refused: a web page of another site would reach the runtime through the browser under a
  name of its own (DNS rebinding). A client on another computer is always refused. Behind a
  reverse proxy or port forwarder on the runtime's computer, use `token`: every client it passes
  on would be local.
- `token`: every client sends the `X-Trust-Token` header with `runtime.control.auth_token` or a
  token from pairing.

Validation constraints:

| Condition | Requirement | Example |
| --- | --- | --- |
| `auth = "token"` | `runtime.control.auth_token` must be set | `auth = "token"` with `runtime.control.auth_token = "secret"` |
| `tls = true` | `runtime.tls.mode` must not be `"disabled"` | enable `[runtime.tls]` before serving HTTPS |
| remote listen + `runtime.tls.require_remote = true` | `tls` must be `true` | `listen = "0.0.0.0:8080"` requires `tls = true` |

### `[runtime.web.hmi]`

Who may log in to the runtime HMI at `/hmi`, how long a login lasts, and which points its controls
may write (specification 39 §12).

Defaults when omitted:

```toml
[runtime.web.hmi]
idle_minutes = 15
session_hours = 12
```

Without a `[[runtime.web.hmi.user]]` table nobody can log in, so the display shows its values and
accepts no command. Without a `[[runtime.web.hmi.write]]` table no point can be written: the write
policy refuses every point that it does not name.

Accepted keys:

- `idle_minutes`: a session ends after this many minutes without a command or interaction.
- `session_hours`: a session ends after this many hours, whatever its activity.
- `[[runtime.web.hmi.user]]`, one table for each user:
  - `name`: the name that the user logs in with;
  - `role = "viewer" | "operator" | "engineer"`: a `viewer` sees the pages and their values, an
    `operator` also uses the controls that an operator may, and an `engineer` may do whatever an
    operator may and what needs an engineer, such as writing the points that only an engineer may
    write and changing settings;
  - `password`: the hash of the password, `pbkdf2-sha256:<iterations>:<salt>:<hash>`, which
    [`trust-runtime hmi-password`](../cli/trust-runtime.md#hmi-password) prints and the HMI
    Builder's **Add user…** writes. Never write the password itself.
- `[[runtime.web.hmi.write]]`, one table for each rule of the write policy:
  - `path`: the point that the rule covers, named as an HMI binding names it: a global, or a
    variable of a program instance, or a member or an element below one, such as `Tank.Setpoint`.
    `Loop.Tuning.*` covers every point below `Loop.Tuning`, but not `Loop.Tuning` itself. Letter
    case does not count;
  - `role = "operator" | "engineer"`: the lowest role that may write the point;
  - `min`, `max`: the lowest and the highest number that may be written. Each is optional.

How the write policy applies:

- Where several rules cover a point, the most specific one applies: the rule for the point's own
  path, else the `.*` rule with the longest path. With `Loop.*` for an `operator` and
  `Loop.Tuning.*` for an `engineer`, `Loop.Setpoint` needs an operator and `Loop.Tuning.Gain` an
  engineer.
- `min` and `max` limit a number that a control writes. A number outside them is refused, and the
  refusal says which limit it breaks.
- A control on a page can narrow its rule, never widen it: the control's own `role` can only raise
  the role needed, and its own `min` and `max` can only narrow the limits. A control that needs
  more than the rules allow is an error in the HMI Builder; its quick fix **Allow writing** adds
  the rule that the control needs to this file.
- A control's method command, such as a motor's `Start`, needs no write rule. It needs the control's
  own role, `operator` unless the control says `engineer`, raised to the rule's role when a rule
  covers the instance.
- Every command needs the login of a named user, so that the audit log names a person, even where
  `auth = "local"` lets the browser in as Admin. After five wrong passwords, a user is refused for
  a minute; other users are not.

This is the policy of the example `hmi_tank_level` (its demo users' passwords equal their names;
the hashes are left out here). The operator changes the level setpoint between 0.2 m and 2.6 m and
runs the pump; only the engineer may simulate a motor overload, to try the trip:

```toml
[runtime.web.hmi]
idle_minutes = 15

[[runtime.web.hmi.user]]
name = "operator"
role = "operator"
password = "pbkdf2-sha256:600000:<salt>:<hash>"

[[runtime.web.hmi.user]]
name = "engineer"
role = "engineer"
password = "pbkdf2-sha256:600000:<salt>:<hash>"

[[runtime.web.hmi.write]]
path = "Tank.Setpoint"
role = "operator"
min = 0.2
max = 2.6

[[runtime.web.hmi.write]]
path = "Tank.PumpRun"
role = "operator"

[[runtime.web.hmi.write]]
path = "Tank.OverloadTest"
role = "engineer"
```

Validation constraints:

| Condition | Requirement | Example |
| --- | --- | --- |
| `idle_minutes`, `session_hours` | at least 1 | `idle_minutes = 0` is refused |
| a user's `name` | not empty, and no two users share it, whatever its case | `Anna` and `anna` are refused |
| a user's `role` | `viewer`, `operator` or `engineer` | `role = "admin"` is refused |
| a user's `password` | a hash of at least 10,000 iterations | the output of `trust-runtime hmi-password` |
| a rule's `path` | a point's path, optionally ending with `.*` | `Tank.Setpoint`, `Loop.Tuning.*` |
| a rule's `role` | `operator` or `engineer` | `role = "viewer"` is refused |
| a rule's `min`, `max` | numbers, `min` not above `max` | `min = 5.0` with `max = 1.0` is refused |

A section that breaks a constraint stops the runtime's start, and `trust-runtime check` refuses it;
the message names the key. In VS Code, a rule's `path` goes to the declaration of its point, and a
`path` that names nothing in the program is underlined as a warning, as the rule then covers no
point (see [Editing them in VS Code](index.md#editing-them-in-vs-code)).

### `[runtime.tls]`

Defaults when omitted:

```toml
[runtime.tls]
mode = "disabled"
require_remote = false
```

Accepted keys:

- `mode = "disabled" | "self-managed" | "provisioned"`
- `cert_path`
- `key_path`
- `ca_path`
- `require_remote`

Validation constraints:

| Condition | Requirement | Example |
| --- | --- | --- |
| `mode != "disabled"` | set both `cert_path` and `key_path` | `mode = "self-managed"` with PEM files |
| `mode = "provisioned"` | set `ca_path` in addition to cert/key | provisioned PKI bundle |

`ca_path` names the CA bundle (PEM) of your site. When the runtime calls another runtime over
HTTPS (a Runtime Cloud dispatch, its control and I/O proxies, and the web UI's probe, proxies and
remote state view), it trusts the certificates of this bundle alone, not the public roots, and the
other runtime's certificate must name the address the call goes to. Without `ca_path`, such a call
trusts the public roots. A bundle that holds no certificate stops the runtime's start.

#### Post-quantum key exchange

truST's TLS connections offer the hybrid post-quantum key exchange X25519MLKEM768, ML-KEM-768 together
with X25519, before the classical X25519, secp256r1 and secp384r1. That holds for the web server and
the mesh, which use the certificates above, for MQTT I/O, for PostgreSQL, TimescaleDB, MySQL and
SQL Server connections, for the search's probe of MQTT brokers, for the language server's connection
to a simulator, and for every HTTPS request that the runtime, the language server and `trust-dev`
make: alert webhooks, InfluxDB 3, calls to other runtimes, toolchain downloads, the HMI Builder's
deployment and `trust-dev rust audit`. A browser or server that supports the hybrid, as current
Chrome, Edge and Firefox do, negotiates it, so traffic recorded today cannot be decrypted later with a
quantum computer. One without it negotiates X25519 and connects as before. Nothing needs configuring,
and the certificates stay as they are.

The hybrid belongs to TLS 1.3. A TLS 1.2 connection, which MQTT I/O accepts from older brokers, uses
classical ECDHE. So does a SQL Server connection under `tls = "require"`: SQL Server speaks TLS 1.3
only with TDS 8.0's strict encryption, which `tls = "strict"` selects.

Every TLS client of truST is rustls, the same on Windows, macOS and Linux. It speaks TLS 1.2 and 1.3
with ECDHE key exchange and AES-GCM or ChaCha20-Poly1305, and it accepts a server's certificate only
when the certificate's subject alternative names hold the host name or address that truST connects
to, as browsers require (a SQL Server connection string can name another host to check, with
`HostNameInCertificate`), and the certificate is an X.509 version 3 certificate of a server, not of
a certificate authority (`CA:TRUE`). A server limited to TLS 1.0 or 1.1, or whose certificate names
it only in its common name or is a self-signed certificate made with `openssl req -x509`, does not
connect: give the server a current TLS configuration and certificate. The OpenOT database
persistence guide shows how to make one
([TLS](../../operate/openot-database-persistence.md#tls)).

### `[runtime.deploy]`

| Key | Type | Default | Notes |
| --- | --- | --- | --- |
| `require_signed` | bool | `false` | Enforces signed deployment artifacts. A deployment is checked against the installed file's policy, so it cannot lift the requirement or name its own keyring with the `runtime.toml` it carries. |
| `keyring_path` | string | none | Required when `require_signed = true`. |

### `[runtime.discovery]`

Defaults when omitted:

```toml
[runtime.discovery]
enabled = true
service_name = "truST"
advertise = true
interfaces = []
```

Accepted keys:

- `enabled`
- `service_name`
- `advertise`
- `interfaces = ["eth0", ...]`
- `host_group`

### `[runtime.mesh]`

Defaults when omitted:

```toml
[runtime.mesh]
enabled = false
role = "peer"
listen = "0.0.0.0:5200"
connect = []
tls = false
publish = []
subscribe = {}
zenohd_version = "1.7.2"
plugin_versions = {}
```

Accepted keys:

- `enabled`
- `role = "peer" | "client" | "router"`
- `listen`
- `connect`
- `tls`
- `auth_token`
- `publish`
- `subscribe`
- `zenohd_version`
- `plugin_versions`

A mesh links only to the endpoints in `connect` and to the runtimes that connect to its `listen`
endpoint; it does not look for other meshes on the network, and `[runtime.discovery]` links no
mesh. A `subscribe` entry `"<peer>:<path>"` names a peer of the runtime's own site by its resource
name and a peer of another site by `<site>/<resource>`; the runtime's mesh keys are under its own
`[runtime.cloud] site`. Its value names the variable that takes each sample, as a `publish` entry names one: a variable,
a member or an array element, such as `Main.Tank.Level` or `Main.Levels[2]`; a sample for a constant is refused with a
`write_rejected` event. A `publish` entry or a `subscribe` value that takes nothing, a misspelt name, an instance or,
for `subscribe`, a constant, is warned of with the event `mesh_name_unmatched` each time the runtime starts its program,
as it starts and when a `restart` loads the program again, and by
`trust-runtime validate` with a `warning:` line before `Project ok`; the project still starts. A mesh that listens on a network address accepts every runtime that connects to it unless
`auth_token` is set. Set it to a long random secret of your own, the same on every runtime of the mesh; the examples
ship none.

Validation constraints:

| Condition | Requirement | Example |
| --- | --- | --- |
| `runtime.mesh.tls = true` | runtime TLS must be enabled | mesh listener using the runtime TLS certificate set |
| remote mesh listen + `runtime.tls.require_remote = true` | mesh TLS must be on | `listen = "0.0.0.0:5200"` with `tls = true` |

### `[runtime.ads]`

This optional section enables the Beckhoff ADS client runtime path. The ADS
point grammar lives in [`ads.toml`](ads-toml.md); `runtime.toml` only controls
whether that project source file is loaded and how often the background worker
wakes.

Defaults when omitted:

```toml
[runtime.ads]
enabled = false
config_path = "ads.toml"
worker_tick_interval_ms = 20
```

Accepted keys:

| Key | Type | Default | Notes |
| --- | --- | --- | --- |
| `enabled` | bool | `false` | Loads `ads.toml` and starts ADS workers at runtime startup. |
| `config_path` | string | `ads.toml` | Path to the ADS client config. Relative paths resolve against the runtime bundle root. |
| `worker_tick_interval_ms` | integer | `20` | Background ADS worker wake interval. Must be `>= 1`. The scan cycle does not do socket I/O. |

Validation constraints:

| Condition | Requirement | Example |
| --- | --- | --- |
| `enabled = true` | `config_path` must point at a readable ADS config | `config_path = "ads.toml"` |
| `enabled = true` at startup | the runtime has the ADS client, feature `ads-wire` | every released `trust-runtime` (on by default) |
| always | `worker_tick_interval_ms >= 1` | `worker_tick_interval_ms = 20` |

### `[runtime.ads_server]`

This optional section exposes selected truST runtime globals as Beckhoff ADS
symbols. It is the ADS-server direction: external ADS clients connect to truST.
The ADS client import path above uses `[runtime.ads]` and `ads.toml`; server
mode is configured entirely here.

Defaults when omitted:

```toml
[runtime.ads_server]
enabled = false
ads_port = 851
insecure_transport = false
writes_enabled = false
symbol_namespace = ""
allow_unpinned_clients = false
unsafe_allow_public_bind = false
max_symbols = 256
max_clients = 8
max_subscriptions_per_client = 64
max_total_subscriptions = 256
max_frame_bytes = 65536
max_sumup_items = 512
max_write_bytes = 8192
max_string_bytes = 4096
read_timeout_ms = 5000
idle_timeout_ms = 60000
min_notification_cycle_ms = 50
expose = []
writable = []
allow_clients = []
```

Minimal enabled example:

```toml
[runtime.ads_server]
enabled = true
listen = "192.168.77.10"
ams_net_id = "192.168.77.10.1.1"
ads_port = 851
insecure_transport = true
writes_enabled = false
expose = ["global.TankLevel", "global.PumpRunning", "global.StatusWord"]
writable = []

[[runtime.ads_server.clients]]
ams_net_id = "192.168.77.20.1.1"
source_ip = "192.168.77.20"
```

Accepted keys:

| Key | Type | Default | Notes |
| --- | --- | --- | --- |
| `enabled` | bool | `false` | Starts the ADS server listener (feature `ads-server`, which every released `trust-runtime` has). |
| `listen` | IP string | none | Required when enabled. Must be one concrete local IP address; `0.0.0.0` and `::` are rejected. |
| `ams_net_id` | string | derived from IPv4 `listen` | Six-byte AMS Net ID exposed by truST. Required when `listen` is not IPv4. |
| `ads_port` | integer | `851` | Logical AMS target port served by truST. The TCP listener still uses ADS router port `48898`. |
| `insecure_transport` | bool | `false` | Required acknowledgement for classic plain ADS. |
| `writes_enabled` | bool | `false` | Global ADS write-back gate. |
| `symbol_namespace` | string | `""` | Optional prefix for exposed ADS symbol names. |
| `expose` | string array | `[]` | Glob allowlist of runtime globals to publish. Empty means publish nothing. |
| `writable` | string array | `[]` | Glob allowlist of published symbols that ADS clients may write when `writes_enabled = true`. |
| `allow_unpinned_clients` | bool | `false` | Lab/loopback escape hatch for AMS-Net-ID-only clients. Does not satisfy production-ready proof. |
| `unsafe_allow_public_bind` | bool | `false` | Explicit override for public/NAT-suspect listen addresses. |
| `max_symbols` | integer | `256` | Maximum exposed symbols. |
| `max_clients` | integer | `8` | Maximum concurrent ADS clients. |
| `max_subscriptions_per_client` | integer | `64` | Per-client notification subscription cap. |
| `max_total_subscriptions` | integer | `256` | Global notification subscription cap. |
| `max_frame_bytes` | integer | `65536` | Maximum accepted AMS/TCP frame size. |
| `max_sumup_items` | integer | `512` | Maximum sum-up request items. |
| `max_write_bytes` | integer | `8192` | Maximum single write payload. |
| `max_string_bytes` | integer | `4096` | Longest `STRING`, in characters, that the server publishes; a global declared longer is not published. |
| `read_timeout_ms` | integer | `5000` | Socket read timeout. |
| `idle_timeout_ms` | integer | `60000` | Idle client timeout. |
| `min_notification_cycle_ms` | integer | `50` | Lower bound for accepted notification cycle requests. |

Structured clients:

```toml
[[runtime.ads_server.clients]]
ams_net_id = "192.168.77.20.1.1"
source_ip = "192.168.77.20"

[[runtime.ads_server.clients]]
ams_net_id = "192.168.77.30.1.1"
source_cidr = "192.168.77.0/24"
```

Legacy unpinned clients are accepted only when explicitly enabled for lab
work:

```toml
[runtime.ads_server]
allow_unpinned_clients = true
allow_clients = ["127.0.0.1.1.100"]
```

Validation constraints:

| Condition | Requirement | Example |
| --- | --- | --- |
| `enabled = true` | `listen` must be set and must not be unspecified | `listen = "192.168.77.10"` |
| `enabled = true` | `insecure_transport = true` is required for v1 plain ADS | explicit acknowledgement |
| `enabled = true` at startup | the runtime has the ADS server, feature `ads-server` | every released `trust-runtime` (on by default) |
| `listen` is public or NAT-suspect | rejected unless `unsafe_allow_public_bind = true` | avoid exposing plain ADS on public networks |
| production client entries | each `[[runtime.ads_server.clients]]` needs `ams_net_id` plus `source_ip` or `source_cidr` | source-pinned allowlist |
| `source_ip` and `source_cidr` | only one may be set per client | no ambiguous source pin |
| `allow_clients` | requires `allow_unpinned_clients = true` | lab/loopback only |
| `writable` | every entry must be covered by `expose` | do not write hidden symbols |
| size/time limits | each numeric limit must be `>= 1` | `max_clients = 8` |

Classic ADS is cleartext and route-based. Keep ADS server mode on a trusted OT
segment, source-pin every production client, and enable writes only for the
smallest safe symbol set. Accepted and rejected ADS writes are audited as
`ads.server.write`.

Secure ADS is not supported in this release; `[runtime.ads_server]` only serves
classic plain ADS and requires `insecure_transport = true` when enabled.

### `[runtime.cloud]`

This section shapes runtime-cloud policy inside `runtime.toml`.

| Key | Type | Default | Notes |
| --- | --- | --- | --- |
| `profile` | string | `dev` | `dev`, `plant`, or `wan` |
| `site` | string | `default-site` | The runtime's site; a runtime of another site names it `<site>/<resource>` (see [Runtime Cloud Profiles](runtime-cloud.md#sites-and-runtime-ids)) |

Optional subsections:

```toml
[runtime.cloud.wan]
allow_write = [
  { action = "cfg_apply", target = "site-b/*" }
]

[runtime.cloud.links]
transports = [
  { source = "runtime_a", target = "runtime_b", transport = "zenoh" }
]
```

Allowed `transport` values:

- `realtime`
- `zenoh`
- `mesh`
- `mqtt`
- `modbus-tcp`
- `opcua`
- `discovery`
- `web`

### `[runtime.openot]`

This optional section enables OpenOT telemetry publishing to a shared-memory
ring. It is separate from plant I/O drivers: the runtime publishes semantic
audit records after output dispatch and fails the scan if the configured
telemetry append fails.

For the attribute-driven authoring path, see
[OpenOT Attribute Authoring](../../develop/openot-authoring.md). That compiler
path generates `Main.OotProducer` by default; use that qualified instance path
with `source = "st-fb"`.

Defaults when omitted:

```toml
[runtime.openot]
enabled = false
path = ""
capacity = 4096
fence_mode = "fenced"
allow_unfenced_for_proof = false
source = "heartbeat"
```

Accepted keys:

| Key | Type | Default | Notes |
| --- | --- | --- | --- |
| `enabled` | bool | `false` | Enables OpenOT shared-memory telemetry publishing. |
| `path` | string | `""` | Shared-memory backing file. Relative paths resolve against the runtime bundle root. Required when `enabled = true`. |
| `capacity` | integer | `4096` | Ring byte capacity. Must be `>= 1`. |
| `fence_mode` | string | `"fenced"` | `"fenced"` for product use, or `"unfenced"` only for controlled proof runs. |
| `allow_unfenced_for_proof` | bool | `false` | Must be `true` when `fence_mode = "unfenced"`. |
| `source` | string | `"heartbeat"` | `"heartbeat"` publishes a runtime heartbeat record per scan. `"st-fb"` publishes encoded records emitted by configured ST OpenOT producer FB instances. |
| `producer_instance` | string | unset | Back-compatible alias for one ST-FB producer. Qualified path to the producer FB instance, for example `"Main.OotProducer"` for attribute-generated programs or `"Main.Producer"` for a hand-authored producer FB. |
| `producer_instances` | array of strings | unset | Preferred when draining more than one ST-FB producer into one ring. Paths are drained in array order. Do not set this together with `producer_instance`. |

Validation constraints:

| Condition | Requirement | Example |
| --- | --- | --- |
| `enabled = true` | `path` must not be empty | `path = "openot.shm"` |
| always | `capacity >= 1` | `capacity = 4096` |
| `fence_mode = "unfenced"` | set `allow_unfenced_for_proof = true` | proof-only A/B run |
| `source = "st-fb"` | set a qualified `producer_instance` or non-empty `producer_instances` | `producer_instances = ["First.OotProducer", "Second.OotProducer"]` |
| `source = "heartbeat"` | omit `producer_instance` and `producer_instances` | default smoke publisher |

Multi-PROGRAM OpenOT authoring generates one hidden producer per `PROGRAM`.
Configure each generated producer explicitly:

```toml
[runtime.openot]
enabled = true
path = "openot.shm"
source = "st-fb"
producer_instances = ["First.OotProducer", "Second.OotProducer"]
```

The runtime drains the listed instances in order and serializes their records
through one shared-memory writer.

In VS Code, a producer goes to the declaration of its function block instance, and
one that names none is underlined as an error, as the runtime would fault at its
first scan; the generated `OotProducer` of a program with an OpenOT attribute is
taken though no source declares it (see
[Editing them in VS Code](index.md#editing-them-in-vs-code)).

#### `[runtime.openot.persistence]`

This optional child section starts the off-scan canonical document consumer.
Both `[runtime.openot].enabled` and persistence `enabled` must be true. The
`backend` discriminator is the only database-selection authority; truST never
falls back to a different backend.

| Key | Type | Default | Notes |
| --- | --- | --- | --- |
| `enabled` | bool | `false` | Enables the persistence worker. |
| `backend` | string | unset | Required when enabled: `sqlite`, `postgresql`, `timescaledb`, `mysql`, `sqlserver`, or `influxdb3`. |
| `batch_size` | integer | `256` | Maximum canonical documents prepared per durable batch. |
| `flush_interval_ms` | integer | `250` | Maximum idle interval between worker attempts. |
| `queue_capacity` | integer | `4096` | Bounded host-side work capacity. |
| `shutdown_timeout_ms` | integer | `5000` | Graceful worker shutdown budget. |
| `retry_initial_ms` | integer | `250` | First transient-failure backoff. |
| `retry_max_ms` | integer | `30000` | Backoff ceiling. |
| `retry_multiplier` | integer | `2` | Bounded exponential multiplier. |
| `retry_max_attempts` | integer | `20` | Consecutive transient failures before persistence faults. |

All sizes, intervals, and retry values must be greater than zero;
`retry_initial_ms` must not exceed `retry_max_ms`. Exactly the table matching
the selected backend is required, and tables for unselected backends are
rejected.

Official release binaries compile every supported adapter. Custom builds may
omit adapters with the `openot-database-sqlite`,
`openot-database-postgresql`, `openot-database-timescaledb`,
`openot-database-mysql`, `openot-database-sqlserver`, and
`openot-database-influxdb3` Cargo features. TOML parsing remains stable in a
reduced build: selecting a recognized omitted adapter fails startup with
`backend_not_available` before truST reads that backend's secret environment
variables or attempts a connection. It never falls back.

Backend tables:

| Table | Required keys | Notes |
| --- | --- | --- |
| `.sqlite` | `path` | Relative paths resolve against the bundle root. |
| `.postgresql` | `connection_url_env`, `schema`, `tls`, `ca_cert_path` | `tls = "require"`; the named environment variable contains the URL. |
| `.timescaledb` | `connection_url_env`, `schema`, `tls`, `ca_cert_path` | Requires the real TimescaleDB extension and creates the OpenOT hypertable. |
| `.mysql` | `connection_url_env`, `database`, `tls`, `ca_cert_path` | Shared by separately verified MySQL and MariaDB products. |
| `.sqlserver` | `connection_url_env`, `schema`, `tls`, `ca_cert_path` | `tls = "require"` for encrypted TDS 7.4 over TLS 1.2, or `tls = "strict"` for TDS 8.0's strict encryption, over TLS 1.3 where the server allows it (SQL Server 2022 and later); Azure SQL is not implied by local SQL Server support. |
| `.influxdb3` | `host_env`, `token_env`, `database`, `spool_path`, `max_bytes`, `ca_cert_path` | Host/token come from environment; the bundle-relative SQLite spool and its positive byte limit are mandatory. |

Complete examples and operational semantics are in
[OpenOT Database Persistence](../../operate/openot-database-persistence.md).

### `[runtime.observability]`

Defaults when omitted:

```toml
[runtime.observability]
enabled = false
sample_interval_ms = 1000
mode = "all"
include = []
history_path = "history/historian.jsonl"
max_entries = 20000
prometheus_enabled = true
prometheus_path = "/metrics"
alerts = []
```

Validation constraints:

| Condition | Requirement | Example |
| --- | --- | --- |
| always | `sample_interval_ms >= 1` | `sample_interval_ms = 1000` |
| always | `max_entries >= 1` | `max_entries = 20000` |
| always | `mode` is `all` or `allowlist` | `mode = "allowlist"` |
| `mode = "allowlist"` | `include` must not be empty | `include = ["Main.Pressure"]` |
| `prometheus_enabled = true` | `prometheus_path` must start with `/` | `prometheus_path = "/metrics"` |

The historian names a program instance's variable by its full path, `Main.Pressure`, and a
global by its declared name. It records a structure or a function block instance by each
member, `Main.Recipe.Temp`, and an array by each element, written with its declared subscripts
as Structured Text writes them: `Main.Levels[1]` is the first element of
`Levels : ARRAY[1..3] OF REAL`, and `Main.Grid[0,2]` an element of
`Grid : ARRAY[0..1, 1..2] OF INT`. An `include` entry records the name that it equals and each
name that it matches as a glob pattern: `Main.Levels[2]` records that element, and
`Main.Recipe.*` every value recorded below `Main.Recipe`. Before 12 December 2026 the historian
numbered an array's elements from 0, whatever their declared bounds.
In VS Code, hovering an `include` entry lists the names that it records, and in `allowlist` mode
an entry that records nothing is underlined (see
[Editing them in VS Code](index.md#editing-them-in-vs-code)).

Alert entries support:

```toml
[[runtime.observability.alerts]]
name = "HighPressure"
variable = "Main.Pressure"
above = 8.5
debounce_samples = 3
hook = "log"
```

Each alert needs:

| Field | Requirement | Example |
| --- | --- | --- |
| `name` | required | `"HighPressure"` |
| `variable` | required, a name the historian records (above) | `"Main.Pressure"` |
| `above` / `below` | provide at least one threshold | `above = 8.5` |
| `debounce_samples` | must be `>= 1` | `debounce_samples = 3` |

The alert compares the recorded value as a number: a BOOL as 0 or 1, a time or a date as the number that the
historian records. A string, a character or an enumeration's value is recorded as text and breaches no limit, and so
does a name that the historian does not record, such as one that no `include` entry records in `allowlist` mode:
such an alert never fires. Letter case counts in `variable`. In VS Code, `variable` goes to the declaration of its
variable, and is underlined where the alert would never fire (see
[Editing them in VS Code](index.md#editing-them-in-vs-code)).

### `[runtime.opcua]`

Defaults when omitted:

```toml
[runtime.opcua]
enabled = false
listen = "0.0.0.0:4840"
endpoint_path = "/"
namespace_uri = "urn:trust:runtime"
publish_interval_ms = 250
max_nodes = 128
expose = []
security_policy = "basic256sha256"
security_mode = "sign_and_encrypt"
allow_anonymous = false
```

Validation constraints:

| Condition | Requirement | Example |
| --- | --- | --- |
| always | `listen`, `endpoint_path`, and `namespace_uri` must not be empty | `listen = "0.0.0.0:4840"` |
| always | `endpoint_path` must start with `/` | `endpoint_path = "/"` |
| always | `publish_interval_ms >= 1` | `publish_interval_ms = 250` |
| always | `max_nodes >= 1` | `max_nodes = 128` |
| `enabled = true` | allow anonymous access or set both `username` and `password` | authenticated endpoint with user/password |
| `security_policy` | must be `none`, `basic256sha256`, or `aes128sha256rsaoaep` | `security_policy = "basic256sha256"` |
| `security_mode` | must be `none`, `sign`, or `sign_and_encrypt` | `security_mode = "sign_and_encrypt"` |

`expose` lists glob patterns over the names the server publishes: a global by its
declared name, such as `TankLevel`, and a program instance's own variable as
`Instance.Variable`, such as `App.Speed` for the variable `Speed` of the program
instance `App`. An instance of a function block or a class, the members of
instances and structures, and a variable marked `{attribute 'hide'}` are not
published. With patterns, only the variables a pattern matches are published;
`expose = []` publishes every variable, at most `max_nodes` of them, the globals
first. An empty `[runtime.ads_server] expose`, by contrast, publishes nothing.

A pattern that matches no variable the server can publish publishes nothing; most
often its name is misspelt or stale. The runtime warns of each such pattern once
the server has read the program's variables, with the event
`opcua_expose_unmatched`, and `trust-runtime validate` prints a `warning:` line
for it before `Project ok`. The project still starts. In VS Code, such a pattern
is underlined as you type, and hovering a pattern lists the variables that it
matches ([Editing them in VS Code](index.md#editing-them-in-vs-code)).

### `[runtime.opcua_client]`

This optional section enables the OPC UA client, which reads nodes of OPC UA
servers into the program's global variables and writes those that it may. The
connections and their nodes live in [`opcua_client.toml`](opcua-client-toml.md);
`runtime.toml` only controls whether that project source file is loaded and how
often each connection's background worker wakes.

Defaults when omitted:

```toml
[runtime.opcua_client]
enabled = false
config_path = "opcua_client.toml"
poll_interval_ms = 250
```

Accepted keys:

| Key | Type | Default | Notes |
| --- | --- | --- | --- |
| `enabled` | bool | `false` | Loads `opcua_client.toml` and starts a worker for each of its connections at runtime startup. |
| `config_path` | string | `opcua_client.toml` | Path to the OPC UA client file. A relative path is in the project folder. |
| `poll_interval_ms` | integer | `250` | How often the background worker of each connection wakes. Must be `>= 10`. The scan cycle does no network I/O. |

Validation constraints:

| Condition | Requirement | Example |
| --- | --- | --- |
| `enabled = true` | `config_path` must point at a readable, valid OPC UA client file | `config_path = "opcua_client.toml"` |
| `enabled = true` at startup | the runtime has the OPC UA client, feature `opcua-wire` | every released `trust-runtime` (on by default) |
| always | `config_path`, when given, must not be blank | `config_path = "opcua_client.toml"` |
| always | `poll_interval_ms >= 10` | `poll_interval_ms = 250` |

### `[runtime.enip]`

This optional section enables the EtherNet/IP driver for Logix controllers: the
cyclic exchange of the tags that [`enip.toml`](enip-toml.md) lists with the
program's global variables. `runtime.toml` only controls whether that project
source file is loaded. A connection's host does not need an entry in
[`[runtime.sockets]`](#runtimesockets), because `enip.toml` is the list of what
the runtime exchanges; the `Comm.EnipMessage` block, whose host comes from the
program, does.

Defaults when omitted:

```toml
[runtime.enip]
enabled = false
config_path = "enip.toml"
```

Accepted keys:

| Key | Type | Default | Notes |
| --- | --- | --- | --- |
| `enabled` | bool | `false` | Loads `enip.toml` and starts a worker for each of its connections at runtime startup. |
| `config_path` | string | `enip.toml` | Path to the EtherNet/IP file. A relative path is in the project folder. |

Validation constraints:

| Condition | Requirement | Example |
| --- | --- | --- |
| `enabled = true` | `config_path` must point at a readable, valid EtherNet/IP file | `config_path = "enip.toml"` |
| always | `config_path`, when given, must not be blank | `config_path = "enip.toml"` |

### `[runtime.s7]`

This optional section enables the Siemens S7 driver, which reads values of S7 CPUs into the
program's global variables and writes those that the program sets, with S7 communication (PUT/GET)
on port 102. The CPUs and their points live in [`s7.toml`](../../connect/external-systems/s7.md);
`runtime.toml` only controls whether that project source file is loaded. The addresses that the
driver may reach are the ones in `[runtime.sockets]`, `connect`.

Defaults when omitted:

```toml
[runtime.s7]
enabled = false
config_path = "s7.toml"
```

Accepted keys:

| Key | Type | Default | Notes |
| --- | --- | --- | --- |
| `enabled` | bool | `false` | Loads `s7.toml` and starts a worker for each of its connections with the program's first scan. |
| `config_path` | string | `s7.toml` | Path to the S7 file. A relative path is in the project folder. |

Validation constraints:

| Condition | Requirement | Example |
| --- | --- | --- |
| `enabled = true` | `config_path` must point at a readable, valid S7 file; the whole file is refused, naming the connection, the point and what to write, before any connection opens | `config_path = "s7.toml"` |
| always | `config_path`, when given, must not be blank | `config_path = "s7.toml"` |

### `[runtime.sockets]`

This optional section lists what the program's socket blocks may reach, such as the Comm
library's `TcpClient`, `TcpServer` and `UdpSocket`. Anything else is refused, and an absent or empty
list allows nothing. The TCP client needs only `connect`, and the TCP server only `listen`. A UDP
socket needs `listen` for its `LocalPort` and `connect` for each host and port it sends to, but
none for its answer to the sender of a datagram that it took; with `LocalPort` 0 it needs no
`listen` entry.

```toml
[runtime.sockets]
connect = ["10.0.0.5:44818", "10.0.1.0/24:102", "plc7.plant.local:48898", "10.0.1.255:2222"]
listen = [2000, "192.168.10.5:2222"]
```

Accepted keys:

| Key | Type | Default | Notes |
| --- | --- | --- | --- |
| `connect` | array of strings | `[]` | The hosts and ports a block may connect or send to, each `<host>:<port>`. The host is an IPv4 address, a network given as its first address and a prefix length (`10.0.1.0/24`; `0.0.0.0/0` is every address), or a host name. |
| `listen` | array of ports and strings | `[]` | The local ports a block may listen or receive on. A port alone allows it on every interface; `<address>:<port>` allows it only on the interface with that address. |

What the entries allow:

- A host-name entry allows that name as a block gives it, in any case, whatever addresses it
  resolves to.
- An address or a network entry allows its addresses, whether a block gives the address or a name
  that resolves to it. The runtime resolves a name only when no name entry allows it and an
  address or a network entry names the same port.
- A broadcast goes only to an address that an address entry names. A network entry allows
  neither `255.255.255.255` nor its own broadcast address.
- A final dot, as in `plc7.plant.local.`, names the same host, in an entry and in a block's
  `Host`.
- A UDP socket with `LocalPort` 0 takes a datagram only from an address and port that an entry of
  `connect` allows, and drops and counts the others; a host-name entry also allows the addresses
  its name resolved to for the socket's own sends.
- A block whose host and port no entry allows fails with `NotAllowed`, and its `LastError` names
  the entry to add.

Validation constraints:

| Condition | Requirement | Example |
| --- | --- | --- |
| every entry | a port from 1 to 65,535 | `"10.0.1.7:102"` |
| a network entry | its first address and a prefix length from 0 to 32 | `"10.0.1.0/24:102"` |
| a host name | labels of letters, digits, hyphens and underscores joined by dots, the last label not all digits | `"plc7.plant.local:48898"` |
| `connect` | no `0.0.0.0` or `0.0.0.0/32`, no `255.255.255.255/32`, and no multicast address or network | `"10.0.1.7:102"`, not `"0.0.0.0:102"`; `"255.255.255.255:2222"`, not `"255.255.255.255/32:2222"` |
| `listen` | an address of the computer's own: not `0.0.0.0`, `255.255.255.255` or a multicast address | `2000` for every interface |

A malformed entry is refused when `runtime.toml` is read, with the list, the entry and what to
write instead.

An Admin can change either list while the program runs, without a restart:

```bash
trust-runtime ctl --project ./my-plc config-set sockets.connect '["10.0.0.5:44818", "10.0.1.0/24:102"]'
```

- The value is the whole list, as this file writes it, and a malformed entry refuses the change.
- Each block's next attempt reads the new list, and an open connection stays open.
- `config-set` does not write `runtime.toml`: the next start, or a restart of the stopped
  program, reads this file's lists again.
- `config-get` shows the lists in use.

## Validation Workflow

Use this loop whenever you edit `runtime.toml`:

```bash
trust-runtime build --project ./my-plc --sources src
trust-runtime validate --project ./my-plc
trust-runtime ctl --project ./my-plc status
```

## Related

- [I/O Binding](../../connect/devices-and-fieldbus/io-binding.md)
- [Runtime Cloud](../../operate/runtime-cloud.md)
- [Compile, Validate, Reload](../../operate/compile-validate-reload.md)
