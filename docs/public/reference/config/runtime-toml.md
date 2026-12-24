# `runtime.toml` Retain, Watchdog, And Fault Configuration

`runtime.toml` defines how one truST runtime instance executes, exposes control
surfaces, and participates in discovery, mesh, and runtime-cloud workflows.

Unknown fields are rejected. The file is validated by the same schema path used
by `trust-runtime validate`, the browser IDE, and runtime startup. In VS Code,
the open file shows what the runtime refuses in it as an error while you type
([Editing them in VS Code](index.md#editing-them-in-vs-code)).

This is the main reference for runtime retain policy, watchdog settings, and
runtime fault policy.

Each section below lists its settings in a table written from the same descriptions
that the VS Code hover shows: the kind of value that a setting takes, its default when
the file leaves it out, or `required` where the section must give it, and what it does.
A relative path is in the project folder, or, where the table says so, in the runtime's
files folder: beside `runtime.toml` in a project folder, and in the store folder for a
runtime started from a program store's `current` link, so that an install or a rollback
keeps the file.

All millisecond values converted to the runtime's signed-nanosecond duration
must also be no greater than `9223372036854` (`i64::MAX / 1_000_000`); larger
TOML integers are rejected rather than overflowing or panicking.

Documented defaults apply only when an optional field is omitted. An explicit
path, listen/connect endpoint, interface, producer path, symbol pattern, or
version entry must remain nonempty after trimming. Lists and maps reject blank
entries rather than silently dropping them, and an explicit blank scalar is
not replaced by its default.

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

<!-- settings: bundle -->

| Setting | Kind | Default | Description |
| --- | --- | --- | --- |
| `version` | whole number | required | The format version of this file. Write `1`; any other value is refused. |

<!-- /settings -->

### `[resource]`

<!-- settings: resource -->

| Setting | Kind | Default | Description |
| --- | --- | --- | --- |
| `cycle_interval_ms` | whole number | required | How often the main scan runs, in milliseconds. At least 1. |
| `max_statements_per_scan` | whole number | `1000000` | The most statements and loop passes one run of a task may take before the runtime ends the scan as an infinite loop. 1 to 4294967295. |
| `name` | text | required | The name of the resource this runtime runs, not empty. It must match the `RESOURCE` that the program's `CONFIGURATION` declares, ignoring case. Other runtimes use it to name this runtime in the mesh and in Runtime Cloud. |
| `tasks` | list of sections | none | Task entries that the runtime checks but does not apply: the program's tasks, with their intervals, priorities and programs, come from the `TASK` declarations of its `CONFIGURATION`. |

<!-- /settings -->

#### `[[resource.tasks]]`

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

<!-- settings: resource.tasks[] -->

| Setting | Kind | Default | Description |
| --- | --- | --- | --- |
| `interval_ms` | whole number | required | The task's interval, in milliseconds. At least 1. |
| `name` | text | required | The name of the task. Not empty. |
| `priority` | whole number | required | The task's priority, 0 to 255. |
| `programs` | list of texts | required | The program instances of the task. At least one; no entry is empty. |
| `single` | text | — | The name of the task's `SINGLE` event input, if it has one. |

<!-- /settings -->

## Runtime Sections

### `[runtime]`

How this runtime instance executes. Its sections are described below; the table lists
them with its one setting of its own.

<!-- settings: runtime -->

| Setting | Kind | Default | Description |
| --- | --- | --- | --- |
| `ads` | section | off | The Beckhoff ADS client: loads the points described in `ads.toml` and talks to the ADS devices they name. |
| `ads_server` | section | off | The Beckhoff ADS server: lets external ADS clients read, and where allowed write, selected globals of this runtime. Only plain, unencrypted ADS is served. |
| `cloud` | section | — | Runtime Cloud policy: the profile, this runtime's site, the rules for writes to other runtimes and the preferred links between runtimes. |
| `control` | section | required | How tools such as `trust-runtime ctl` and the VS Code extension reach this runtime: the control endpoint, its access token and the debug mode. |
| `deploy` | section | — | Rules for deployments sent to this runtime, such as requiring a signature. |
| `discovery` | section | discovery runs with its defaults | How this runtime announces itself on the local network with mDNS and finds other runtimes. |
| `enip` | section | off | The EtherNet/IP client: reads and writes the tags of Logix controllers, as described in `enip.toml`. |
| `events` | section | the default capacity | The event store, where the runtime keeps its newest events. |
| `execution_backend` | text | — | No longer selects anything: every runtime runs the compiled program, so leave it out. `vm` and `native` are still accepted so that older projects start; `interpreter` and any other value are refused. |
| `fault` | section | required | What the runtime does when the program faults. |
| `identify` | section | no identify output | The output that `trust-runtime identify` blinks. |
| `log` | section | required | How much the runtime writes to its log. |
| `mesh` | section | the mesh is off | The runtime-to-runtime mesh, built on Zenoh: which values this runtime publishes to its peers and which it takes from them. |
| `observability` | section | off | The historian: the runtime records variables to a history file, raises alerts and serves metrics in Prometheus format. |
| `opcua` | section | off | The OPC UA server: publishes selected variables of this runtime to OPC UA clients. |
| `opcua_client` | section | off | The OPC UA client: reads selected nodes from external OPC UA servers, as described in `opcua_client.toml`. |
| `openot` | section | off | OpenOT telemetry: the runtime publishes records to a shared-memory ring that OpenOT collectors read, and can store them in a database. |
| `realtime` | section | no real-time checks | Linux real-time settings. At start the runtime checks the scan thread against them; it locks memory and pins CPUs itself, but the scheduler policy and priority come from the service manager. |
| `retain` | section | required | How the values of `RETAIN` variables are kept across a restart or a power loss. |
| `s7` | section | off | The Siemens S7 driver: reads and writes the points that `s7.toml` describes in S7 CPUs, over PUT/GET. |
| `sockets` | section | the blocks reach nothing | What the program's TCP and UDP blocks may reach: the hosts and ports they may connect and send to, and the local ports they may listen and receive on. Anything else is refused. |
| `tls` | section | TLS is off | The certificate set that the web server and the mesh use for TLS. |
| `trace` | section | no flight recorder | The flight recorder, which keeps the most recent cycles: a fault then leaves a trace of what led to it. |
| `watchdog` | section | required | Supervises the scan time and acts when a scan takes too long or hangs. |
| `web` | section | the server runs with its defaults, on `0.0.0.0:8080` | The built-in web server: the web interface, the runtime HMI at `/hmi` and the web API. |

<!-- /settings -->

### `[runtime.control]`

<!-- settings: runtime.control -->

| Setting | Kind | Default | Description |
| --- | --- | --- | --- |
| `auth_token` | text | no token, except that the default endpoint on Windows generates one at each start | The secret that clients send with control requests. Needed for a `tcp://` or `tls://` endpoint and for `[runtime.web] auth = "token"`. |
| `debug_enabled` | `true` or `false` | `true` when `mode` is `debug`, otherwise `false` | Turns the debug surface on: attach a debugger, pause, resume, step, evaluate, set and force variables. |
| `endpoint` | text | a socket in the project's `.trust-runtime` folder; on Windows, a loopback port chosen at each start | Where the runtime listens for control requests: `unix:///absolute/path` on Linux and macOS, or `tcp://127.0.0.1:port` on a loopback address, for clients on this computer; or `tls://<address>:<port>` on any address, for clients on other computers, which needs `[runtime.tls]` with a certificate and a key. A `tcp://` or `tls://` endpoint needs `auth_token`. |
| `mode` | text | `"production"` | The runtime's control mode: for production or for development. Values: **`"production"`**: `pause` and `resume` act on the resource's scheduler, and the debug surface is off unless `debug_enabled = true`. **`"debug"`**: For development: `pause` holds the scan at its next statement, and `debug_enabled` defaults to `true`. |
| `start_paused` | `true` or `false` | `false` | Starts the program paused: no scan runs until `resume`. Needs `debug_enabled = true` or `mode = "debug"`, because only `resume` ends the pause. |

<!-- /settings -->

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
endpoint and its process ID. For a `tls://` endpoint the file also holds `cert_sha256`, the SHA-256 of
the runtime's certificate, which a client on the same computer pins, so that it trusts exactly that
certificate (`trust-runtime ctl endpoint --json` prints it). On Unix-like systems the file has mode 0600 and also holds a token that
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

<!-- settings: runtime.log -->

| Setting | Kind | Default | Description |
| --- | --- | --- | --- |
| `level` | text | required | Which messages the runtime writes to its log. The case does not matter. Values: **`"error"`**: Errors only, the fewest messages. **`"warn"`**: Errors and warnings. Also written `warning`. **`"info"`**: Errors, warnings and information. **`"debug"`**: All of these, and details for finding a fault. **`"trace"`**: Everything, the most messages. |

<!-- /settings -->

### `[runtime.events]`

<!-- settings: runtime.events -->

| Setting | Kind | Default | Description |
| --- | --- | --- | --- |
| `capacity` | whole number | `1000`; a chip uses its own default | The newest events the event store keeps; a newer event displaces the oldest. 1 to 1000000. |

<!-- /settings -->

`status` reports the capacity as `event_capacity`. On a chip, the default and the largest
capacity come from its chip file: 200 on the ESP32-C6 and 1,000 on the STM32U5A9, and a
larger value is refused. On a chip, a program whose `[runtime.control] debug_enabled` is on
also keeps the debugger's buffer of stops beside its memory, one stop for each event, about
89 bytes each on the ESP32-C6 (17,860 bytes for its 200): a lower capacity leaves the program
that much more memory.

### `[runtime.trace]`

<!-- settings: runtime.trace -->

| Setting | Kind | Default | Description |
| --- | --- | --- | --- |
| `flight_recorder` | whole number | — | The cycles `n` of which the runtime always keeps the last `n` to `2n`, so that a fault leaves a trace of what led to it. `0` or absent keeps no flight recorder. When the memory cannot be reserved, the resource starts without one. |

<!-- /settings -->

The flight recorder keeps the records of the last `n` to `2n` cycles and the program's state
at the first of them, which it takes every `n` cycles. When the resource faults, it keeps
those cycles, up to the faulted one, as the fault's trace.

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

<!-- settings: runtime.identify -->

| Setting | Kind | Default | Description |
| --- | --- | --- | --- |
| `output` | text | no identify output | The output that `identify` blinks: an output bit such as `%QX0.7`, or a GPIO line such as `gpio:17`. The program must not use that output, and a `%QX` bit needs an I/O driver in `io.toml` that carries it. |

<!-- /settings -->

`output` takes one of two forms:

- An I/O address written exactly `%QX<byte>.<bit>` in decimal without leading zeros, such as
  `"%QX0.7"`: one bit of the output process image, which the runtime sets in a copy of the
  image that it hands to the I/O drivers, so an I/O driver of `io.toml` must carry that bit to
  the real output.
- A GPIO line written `gpio:<line>` in decimal, such as `"gpio:17"`: a line of the chip that
  the first enabled `gpio` driver names, or of `/dev/gpiochip0` without one, which the runtime
  requests as an output and drives directly.

Spaces around the value do not matter. Another form and an empty string are rejected.

A section without `output` means the runtime has no identify output, and `identify` answers
`identify_not_configured`. The program must not use the output: a project whose program binds the
bit, whose `io.toml` maps the GPIO line, or whose address lies beyond the output image is refused by
`run`, `play`, `validate`, `check` and `ide serve`, and by a restart that reloads a stopped program,
which reads this section again. Use [`trust-runtime identify`](../cli/trust-runtime.md#identify) to
blink the output; it works while the resource runs, is paused, is stopped or is faulted. An output
that `[[io.safe_state]]` gives a safe value keeps it while a stop or a fault is in force. A chip
does not read this section yet.

### `[runtime.retain]` (retain policy)

<!-- settings: runtime.retain -->

| Setting | Kind | Default | Description |
| --- | --- | --- | --- |
| `mode` | text | required | What the runtime keeps across a restart. Values: **`"none"`**: Keeps nothing across a restart. **`"file"`**: Saves the `RETAIN` variables to the file at `path`, and reads them back at the start. |
| `path` | text | — | The file that holds the retained values. Needed when `mode` is `file`. A relative path is in the runtime's files folder, normally the project folder. |
| `save_interval_ms` | whole number | required | How often the retained values are saved, in milliseconds. At least 1. |

<!-- /settings -->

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

<!-- settings: runtime.watchdog -->

| Setting | Kind | Default | Description |
| --- | --- | --- | --- |
| `action` | text | required | What the runtime does when the watchdog trips. Values: **`"halt"`**: Drives the outputs to the safe values of `[[io.safe_state]]`, if any, and halts the resource. **`"safe_halt"`**: The same as `halt`: drives the outputs to the safe values of `[[io.safe_state]]`, if any, and halts the resource. **`"restart"`**: Restarts the program, at most three times in a row. When no restart follows, drives the outputs to the safe values of `[[io.safe_state]]`, if any, and halts the resource. |
| `enabled` | `true` or `false` | required | Whether the watchdog supervises the scan time. With `false`, a scan that takes too long or hangs is not detected. |
| `hang_action` | text | `"fault"` | What the runtime does when a scan never returns. Ignored unless `enabled = true`. Values: **`"fault"`**: Records a watchdog fault and keeps serving the control plane, which then refuses `pause`, `resume` and `restart` until the process restarts. **`"abort"`**: Ends the process with status 70, so that a service manager can restart it. |
| `timeout_ms` | whole number | required | The longest a scan may run before the watchdog trips, in milliseconds. At least 1. |

<!-- /settings -->

A hang, a scan that never returns, is recorded as a watchdog-timeout fault while the blocked
call is still running. Under `hang_action = "fault"` the process keeps serving the control
plane, which then refuses `pause`, `resume`, `restart` and `bytecode reload` until the process
is restarted. `abort` exits the process with status 70 right after the fault is recorded, so
no destructors run and a service manager can restart it. With `enabled = false` there is no
supervisor, so a hang is not detected. A change of `hang_action` through `config.set` takes
effect at the next start.

### `[runtime.fault]` (fault policy)

<!-- settings: runtime.fault -->

| Setting | Kind | Default | Description |
| --- | --- | --- | --- |
| `policy` | text | required | What the runtime does when the program faults. A halted resource stays faulted until a `restart` command. Values: **`"halt"`**: Halts the resource. **`"safe_halt"`**: Drives the outputs to the safe values of `[[io.safe_state]]`, then halts the resource. **`"restart"`**: Restarts the program, at most three times in a row. When no restart follows, drives the outputs to the safe values of `[[io.safe_state]]`, if any, and halts the resource. |

<!-- /settings -->

A halting fault (`halt` or `safe_halt`, a watchdog `halt` or `safe_halt` action, or an exhausted restart budget) leaves the resource `Faulted`. The runtime process keeps serving the control plane. `ctl restart warm` or `ctl restart cold` recovers it, and the process exits with status 1 when it stops while faulted.

### `[runtime.realtime]`

The Linux real-time checks of the scan thread. The runtime locks its memory and pins its scan
thread to CPUs itself; the scheduler policy and the priority come from the service manager or
`chrt`, and the runtime only checks them. [PREEMPT_RT Deployment](../../operate/preempt-rt.md)
shows a complete profile, its systemd unit and how to verify it.

<!-- settings: runtime.realtime -->

| Setting | Kind | Default | Description |
| --- | --- | --- | --- |
| `cpu_affinity` | list of whole numbers | no pinning | The CPU numbers that the runtime pins its scan thread to, such as `[2, 3]`, each at most once. Ignored unless `enabled = true`. |
| `enabled` | `true` or `false` | `false` | Turns the Linux real-time checks on at start; needs `scheduler` to be `fifo` or `rr`. Linux only. |
| `lock_memory` | `true` or `false` | `false` | Locks all current and future memory of the runtime into RAM at start, so that it is never swapped out. Ignored unless `enabled = true`. |
| `priority` | whole number | `70` | The real-time priority the scan thread is expected to have, 0 to 99, and at least 1 with `fifo` or `rr`. The runtime checks it but does not set it. |
| `require_preempt_rt_kernel` | `true` or `false` | `false` | Requires the kernel to report `PREEMPT_RT`; when it does not, the check records an error. Ignored unless `enabled = true`. |
| `scheduler` | text | `"other"` | The Linux scheduler policy the scan thread is expected to run under. The runtime checks it but does not set it; set it with the service manager or `chrt`. Values: **`"other"`**: The normal time-sharing policy, `SCHED_OTHER`. **`"fifo"`**: The real-time policy `SCHED_FIFO`, first in, first out. **`"rr"`**: The real-time policy `SCHED_RR`, round-robin. Also written `round-robin` or `round_robin`. |
| `strict` | `true` or `false` | `false` | Refuses to start when the real-time checks find a mismatch; otherwise the runtime starts and reports the posture as degraded. Ignored unless `enabled = true`. |

<!-- /settings -->

## Networked / Optional Interfaces

### `[runtime.web]`

<!-- settings: runtime.web -->

| Setting | Kind | Default | Description |
| --- | --- | --- | --- |
| `auth` | text | `"local"` | Who may use the web pages and the API. Values: **`"local"`**: Admits a browser on the runtime's own computer without a credential when it opens `localhost` or a loopback address. **`"token"`**: Every client sends the token in the `X-Trust-Token` header. Needs `[runtime.control] auth_token`. |
| `enabled` | `true` or `false` | `true` | Whether the web server runs. |
| `hmi` | section | — | Users, sessions and the write policy of the runtime HMI at `/hmi`. A command from the display needs a logged-in user, and a point can be written only where a `[[runtime.web.hmi.write]]` rule allows it. |
| `listen` | text | `0.0.0.0:8080`, every network interface | The address and port the web server listens on, written `host:port`. |
| `tls` | `true` or `false` | `false` | Serves HTTPS with the certificate of `[runtime.tls]`, whose `mode` must not be `disabled`. Must be `true` when the web server is on, `listen` is not a loopback address and `[runtime.tls] require_remote` is `true`. |

<!-- /settings -->

`[runtime.web.hmi]` holds the users and the write policy of the runtime HMI (see
[below](#runtimewebhmi)).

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

<!-- settings: runtime.web.hmi -->

| Setting | Kind | Default | Description |
| --- | --- | --- | --- |
| `idle_minutes` | whole number | `15` | Minutes without a command or interaction before an HMI session ends. At least 1. |
| `session_hours` | whole number | `12` | Hours after which an HMI session ends whatever its activity. At least 1. |
| `user` | list of sections | nobody can log in, so the display accepts no command | The users who may log in to the runtime HMI. Write one `[[runtime.web.hmi.user]]` table per user. |
| `write` | list of sections | — | The write policy of the runtime HMI: one rule per point, or per `path.*` group of points. A point that no rule covers cannot be written. The most specific rule applies: an exact path first, then the longest `path.*`. |

<!-- /settings -->

Without a `[[runtime.web.hmi.user]]` table nobody can log in, so the display shows its values and
accepts no command. Without a `[[runtime.web.hmi.write]]` table no point can be written: the write
policy refuses every point that it does not name.

#### `[[runtime.web.hmi.user]]`

One table for each user. An `engineer` may do whatever an operator may and what needs an
engineer, such as writing the points that only an engineer may write and changing settings.
`password` holds the hash of the password, `pbkdf2-sha256:<iterations>:<salt>:<hash>`, which
[`trust-runtime hmi-password`](../cli/trust-runtime.md#hmi-password) prints, and which the HMI
Builder's **Add user…** and the runtime's **Settings** in Devices & Connections write. Never write the
password itself into the file.

<!-- settings: runtime.web.hmi.user[] -->

| Setting | Kind | Default | Description |
| --- | --- | --- | --- |
| `name` | text | required | The name the user logs in with. Not empty; two users may not have the same name, ignoring case. |
| `password` | text | required | The hash of the password, written `pbkdf2-sha256:<iterations>:<salt>:<hash>` and made by `trust-runtime hmi-password`. Never write the password itself. |
| `role` | text | required | What the user may do. An `engineer` may do whatever an `operator` may. Values: **`"viewer"`**: Sees the pages and their values. **`"operator"`**: Also uses the controls for an operator, and writes the points that an `operator` may write. **`"engineer"`**: Whatever an `operator` may, and what needs an engineer, such as writing the points that only an `engineer` may write and changing settings. |

<!-- /settings -->

#### `[[runtime.web.hmi.write]]`

One table for each rule of the write policy. A rule's `path` names the point as an HMI binding
names it: a global, or a variable of a program instance, or a member or an element below one,
such as `Tank.Setpoint`. `Loop.Tuning.*` covers every point below `Loop.Tuning`, but not
`Loop.Tuning` itself. Letter case does not count.

<!-- settings: runtime.web.hmi.write[] -->

| Setting | Kind | Default | Description |
| --- | --- | --- | --- |
| `max` | number | no upper limit | The highest number that may be written. Must be a finite number. |
| `min` | number | no lower limit | The lowest number that may be written. Must be a finite number, not above `max`. |
| `path` | text | required | The point that the rule covers: a runtime instance path such as `Loop.Setpoint`, or `Loop.Tuning.*` for every member below it. Identifiers are not case-sensitive. |
| `role` | text | required | The lowest role that may write the point. Values: **`"operator"`**: An `operator` or an `engineer` may write the point. **`"engineer"`**: Only an `engineer` may write the point. |

<!-- /settings -->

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

<!-- settings: runtime.tls -->

| Setting | Kind | Default | Description |
| --- | --- | --- | --- |
| `ca_path` | text | — | The CA bundle of your site, a PEM file. Needed when `mode` is `provisioned`. When this runtime calls another runtime over HTTPS it trusts only the certificates of this bundle; without it, it trusts the public roots. |
| `cert_path` | text | — | The server certificate, a PEM file. Needed unless `mode` is `disabled`. A relative path is in the project folder. |
| `key_path` | text | — | The private key of the certificate, a PEM file. Needed unless `mode` is `disabled`. A relative path is in the project folder. |
| `mode` | text | `"disabled"` | Whether the web server and the mesh have a certificate for TLS, and where it comes from. Anything but `disabled` needs `cert_path` and `key_path`. Values: **`"disabled"`**: TLS is off. **`"self-managed"`**: A certificate and key that you supply. Also written `self_managed`. **`"provisioned"`**: A certificate from your site's PKI. Also needs `ca_path`. |
| `require_remote` | `true` or `false` | `false` | When `true`, the web server and the mesh must use TLS (`tls = true`) when they are on and listen on an address that is not a loopback address; otherwise the project is refused. |

<!-- /settings -->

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

<!-- settings: runtime.deploy -->

| Setting | Kind | Default | Description |
| --- | --- | --- | --- |
| `keyring_path` | text | — | The file of trusted deployment signing keys. Needed when `require_signed` is `true`. A relative path is in the project folder. |
| `require_signed` | `true` or `false` | `false` | Accepts a deployment only if it carries a valid signature from a key in the keyring, and a deployment cannot lift this or bring its own keyring. Needs `keyring_path`. |

<!-- /settings -->

A deployment is checked against the policy of the installed `runtime.toml`, so the
`runtime.toml` that it carries can neither lift the requirement nor name its own keyring.

### `[runtime.discovery]`

<!-- settings: runtime.discovery -->

| Setting | Kind | Default | Description |
| --- | --- | --- | --- |
| `advertise` | `true` or `false` | `true` | Whether the runtime announces itself. With `false` it still looks for other runtimes. |
| `enabled` | `true` or `false` | `true` | Whether the runtime announces itself and looks for other runtimes with mDNS. |
| `host_group` | text | — | A label this runtime announces. Runtime Cloud treats runtimes that announce the same label as running on the same computer. Not empty when set. |
| `interfaces` | list of texts | empty | The network interfaces to announce on and to search, such as `["eth0"]`. An empty list uses every interface except loopback. |
| `service_name` | text | `truST` | The first part of the name this runtime announces, which reads `<service_name>-<resource name>`. Not empty. |

<!-- /settings -->

### `[runtime.mesh]`

<!-- settings: runtime.mesh -->

| Setting | Kind | Default | Description |
| --- | --- | --- | --- |
| `auth_token` | text | every runtime that reaches the listen address can join | A shared secret that peers must present to join the mesh; a peer with a missing or different token cannot join. |
| `connect` | list of texts | none | The peers or routers to connect to, each written `host:port`, `tcp://host:port`, `tls://host:port` or as a Zenoh locator such as `tcp/host:port`. The mesh links only to these and to runtimes that connect to it. |
| `enabled` | `true` or `false` | `false` | Whether the mesh runs. |
| `listen` | text | `0.0.0.0:5200` | The address and port the mesh listens on, written `host:port`; a `client` does not listen. Without `auth_token`, any runtime that reaches this address can join. |
| `plugin_versions` | table of names and texts | none | The Zenoh plugins deployed with a `router`, each written `name = "version"`. Every version must be in the `1.7` family, and a `router` needs at least one entry. |
| `publish` | list of texts | none | The values this runtime publishes to its peers, as program variable paths such as `P1.LampOut`, or a member or array element such as `Main.Tank.Level` or `Main.Levels[2]`. |
| `role` | text | `"peer"` | The runtime's role in the mesh. Values: **`"peer"`**: Listens on `listen` and connects to `connect`. **`"client"`**: Only connects to `connect`. **`"router"`**: Listens on `listen` and connects to `connect`, as a Zenoh router. Needs `plugin_versions`. |
| `subscribe` | table of names and texts | none | The values this runtime takes from peers: each entry maps `"<peer>:<path>"` to a local variable path, such as `"PlcB:P1.LampOut" = "P1.RemoteLamp"`. A peer is its resource name, or `<site>/<resource>` in another site. |
| `tls` | `true` or `false` | `false` | Uses the certificate set of `[runtime.tls]` on mesh connections, with no fallback to plain text. Needs `[runtime.tls] mode` other than `disabled`. Must be `true` when the mesh is on, `listen` is not a loopback address and `[runtime.tls] require_remote` is `true`. |
| `zenohd_version` | text | `1.7.2` | The Zenoh version that you deploy, such as `1.7.2`. The mesh checks at start that major and minor are `1.7`; the patch is not checked. |

<!-- /settings -->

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

<!-- settings: runtime.ads -->

| Setting | Kind | Default | Description |
| --- | --- | --- | --- |
| `config_path` | text | `ads.toml` | The ADS client file that describes the points. A relative path is in the project folder. |
| `enabled` | `true` or `false` | `false` | Loads `ads.toml` and starts the ADS client workers when the runtime starts. |
| `worker_tick_interval_ms` | whole number | `20` | How often the background ADS worker wakes, in milliseconds; the scan does no socket I/O. At least 1. |

<!-- /settings -->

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

<!-- settings: runtime.ads_server -->

| Setting | Kind | Default | Description |
| --- | --- | --- | --- |
| `ads_port` | whole number | `851` | The ADS port this server answers to, 1 to 65535. The TCP listener always uses the ADS router port 48898. |
| `allow_clients` | list of texts | none | AMS Net IDs of clients accepted without a source address check, such as `127.0.0.1.1.100`; for lab use. Needs `allow_unpinned_clients = true`. |
| `allow_unpinned_clients` | `true` or `false` | `false` | Accepts clients that give only an AMS Net ID, with no source address check; for lab or loopback use. Needed for `allow_clients`. |
| `ams_net_id` | text | the `listen` address followed by `.1.1`; needed when `listen` is not IPv4 | The six-number AMS Net ID of this server, such as `192.168.77.10.1.1`. |
| `clients` | list of sections | — | The ADS clients that may connect. Each entry gives the client's AMS Net ID and the source address or network it must come from. With no entry, no client may connect. |
| `enabled` | `true` or `false` | `false` | Starts the ADS server so that external ADS clients can connect. Needs `listen` and `insecure_transport = true`. |
| `expose` | list of texts | none | The runtime globals to publish, as glob patterns on the symbol name or the global's name, such as `global.TankLevel` or `Tank*`. An empty list publishes nothing. |
| `idle_timeout_ms` | whole number | `60000` | How long a client may stay idle before the server drops it, in milliseconds. At least 1. |
| `insecure_transport` | `true` or `false` | `false` | Confirms that you accept plain, unencrypted ADS, the only kind served. Must be `true` when `enabled` is `true`. |
| `listen` | text | — | The local IP address the server listens on, such as `192.168.77.10`. It must be one concrete address: `0.0.0.0` and `::` are refused, and so is a public address unless `unsafe_allow_public_bind` is `true`. Needed when `enabled` is `true`. |
| `max_clients` | whole number | `8` | The most ADS clients connected at once. At least 1. |
| `max_frame_bytes` | whole number | `65536` | The largest AMS/TCP frame the server accepts, in bytes. At least 1. |
| `max_string_bytes` | whole number | `4096` | The longest `STRING` the server publishes, in characters: a global declared longer is not published. At least 1. |
| `max_subscriptions_per_client` | whole number | `64` | The most notification subscriptions one client may hold. At least 1. |
| `max_sumup_items` | whole number | `512` | The most items one sum-up request may hold. At least 1. |
| `max_symbols` | whole number | `256` | The most symbols the server publishes. At least 1. |
| `max_total_subscriptions` | whole number | `256` | The most notification subscriptions all clients may hold together. At least 1. |
| `max_write_bytes` | whole number | `8192` | The largest single write the server accepts, in bytes. At least 1. |
| `min_notification_cycle_ms` | whole number | `50` | The shortest notification cycle the server accepts, in milliseconds. At least 1. |
| `read_timeout_ms` | whole number | `5000` | How long the server waits for data on a client's socket, in milliseconds. At least 1. |
| `symbol_namespace` | text | empty | A prefix for the published symbol names, which then read `<namespace>.global.<name>` instead of `global.<name>`. |
| `unsafe_allow_public_bind` | `true` or `false` | `false` | Lets `listen` be a public or NAT-suspect address. Plain ADS must not face a public network. |
| `writable` | list of texts | none | The published symbols that ADS clients may write, as glob patterns, each covered by `expose`. Needs `writes_enabled = true`. |
| `writes_enabled` | `true` or `false` | `false` | Lets ADS clients write at all. They can write only the symbols matched by `writable`. |

<!-- /settings -->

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

#### `[[runtime.ads_server.clients]]`

One table for each ADS client that may connect, pinned to the address or the network that it
connects from:

```toml
[[runtime.ads_server.clients]]
ams_net_id = "192.168.77.20.1.1"
source_ip = "192.168.77.20"

[[runtime.ads_server.clients]]
ams_net_id = "192.168.77.30.1.1"
source_cidr = "192.168.77.0/24"
```

<!-- settings: runtime.ads_server.clients[] -->

| Setting | Kind | Default | Description |
| --- | --- | --- | --- |
| `ams_net_id` | text | required | The AMS Net ID the client uses: six numbers, such as `192.168.77.20.1.1`. |
| `source_cidr` | text | — | The network the client must connect from, in CIDR form such as `192.168.77.0/24`. Set `source_ip` or `source_cidr`, not both. |
| `source_ip` | text | — | The one IP address the client must connect from. Set `source_ip` or `source_cidr`, not both; one of them is needed unless `allow_unpinned_clients` is `true`. |

<!-- /settings -->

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

Runtime Cloud policy: the profile, this runtime's site, the rules for writes to other runtimes
and the preferred links between runtimes. [Runtime Cloud Profiles](runtime-cloud.md) lists the
settings of `[runtime.cloud]` and of its sections:

```toml
[runtime.cloud]
profile = "wan"
site = "site-b"

[runtime.cloud.wan]
allow_write = [
  { action = "cfg_apply", target = "site-b/*" }
]

[runtime.cloud.links]
transports = [
  { source = "runtime_a", target = "runtime_b", transport = "zenoh" }
]
```

### `[runtime.openot]`

This optional section enables OpenOT telemetry publishing to a shared-memory
ring. It is separate from plant I/O drivers: the runtime publishes semantic
audit records after output dispatch and fails the scan if the configured
telemetry append fails.

For the attribute-driven authoring path, see
[OpenOT Attribute Authoring](../../develop/openot-authoring.md). That compiler
path generates `Main.OotProducer` by default; use that qualified instance path
with `source = "st-fb"`.

<!-- settings: runtime.openot -->

| Setting | Kind | Default | Description |
| --- | --- | --- | --- |
| `allow_unfenced_for_proof` | `true` or `false` | `false` | Confirms that `fence_mode = "unfenced"` is meant for a proof run. |
| `capacity` | whole number | `4096` | The size of the ring, in bytes. 1 to 4294967295, the most that the ring's header records. |
| `enabled` | `true` or `false` | `false` | Whether the runtime publishes OpenOT telemetry to the shared-memory ring, which needs Linux or macOS. A failed append fails the scan. |
| `fence_mode` | text | `"fenced"` | The fence mode of the telemetry. Values: **`"fenced"`**: For product use. **`"unfenced"`**: For controlled proof runs only. Needs `allow_unfenced_for_proof = true`. |
| `path` | text | — | The shared-memory file that holds the ring; the runtime creates it at start and OpenOT collectors open the same file. Needed when `enabled` is `true`. A relative path is in the project folder. |
| `persistence` | section | off | Writes the telemetry records to a database, in the background and off the scan. It writes when both `[runtime.openot] enabled` and this section's `enabled` are `true`. Only the table of the chosen `backend` is allowed. |
| `producer_instance` | text | — | The same as a one-entry `producer_instances`: one ST producer function block instance, written `Program.Instance` such as `Main.OotProducer`. Needs `source = "st-fb"`. Set only one of the two keys. |
| `producer_instances` | list of texts | — | The ST producer function block instances to publish from, each written `Program.Instance` such as `Main.OotProducer`, drained in the order listed into one ring. No duplicates. Needed when `source` is `st-fb`; refused with `heartbeat`. |
| `source` | text | `"heartbeat"` | Where the telemetry's records come from. Values: **`"heartbeat"`**: Publishes a runtime heartbeat record on every scan. **`"st-fb"`**: Publishes the records that the ST producer function blocks named in `producer_instances` emit. |

<!-- /settings -->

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

<!-- settings: runtime.openot.persistence -->

| Setting | Kind | Default | Description |
| --- | --- | --- | --- |
| `backend` | text | — | The database to write to. The runtime never falls back to another one. Needed when `enabled` is `true`, with the table of that backend. Values: **`"sqlite"`**: SQLite, set in `[runtime.openot.persistence.sqlite]`. **`"postgresql"`**: PostgreSQL, set in `[runtime.openot.persistence.postgresql]`. **`"timescaledb"`**: TimescaleDB, set in `[runtime.openot.persistence.timescaledb]`. **`"mysql"`**: MySQL, set in `[runtime.openot.persistence.mysql]`. **`"sqlserver"`**: Microsoft SQL Server, set in `[runtime.openot.persistence.sqlserver]`. **`"influxdb3"`**: InfluxDB 3, set in `[runtime.openot.persistence.influxdb3]`. |
| `batch_size` | whole number | `256` | The most records written to the database in one batch. At least 1, and not above `queue_capacity`. |
| `enabled` | `true` or `false` | `false` | Starts the persistence worker. Needs `[runtime.openot] enabled = true`. |
| `flush_interval_ms` | whole number | `250` | The longest the idle worker waits between attempts to write, in milliseconds. At least 1. |
| `influxdb3` | section | — | Settings for `backend = "influxdb3"`. The runtime writes to a local SQLite spool first and delivers to InfluxDB from there, in order. Allowed only with that backend, and needed with it when `enabled` is `true`. |
| `mysql` | section | — | Settings for `backend = "mysql"`, for MySQL and MariaDB. Allowed only with that backend, and needed with it when `enabled` is `true`. |
| `postgresql` | section | — | Settings for `backend = "postgresql"`. Allowed only with that backend, and needed with it when `enabled` is `true`. |
| `queue_capacity` | whole number | `4096` | The most records the worker takes from the ring at one read; when more are waiting, persistence reports an error. At least 1, and not below `batch_size`. |
| `retry_initial_ms` | whole number | `250` | The wait before the first retry after a temporary failure, in milliseconds. At least 1, and not above `retry_max_ms`. |
| `retry_max_attempts` | whole number | `20` | How many temporary failures in a row the worker retries before persistence faults. At least 1. |
| `retry_max_ms` | whole number | `30000` | The longest wait between retries, in milliseconds. At least 1. |
| `retry_multiplier` | whole number | `2` | The factor by which the wait grows after each failed retry, 1 to 16. |
| `shutdown_timeout_ms` | whole number | `5000` | How long the runtime waits for the worker to finish when it stops, in milliseconds. At least 1. |
| `sqlite` | section | — | Settings for `backend = "sqlite"`: a database file on this computer. Allowed only with that backend, and needed with it when `enabled` is `true`. |
| `sqlserver` | section | — | Settings for `backend = "sqlserver"`. Allowed only with that backend, and needed with it when `enabled` is `true`. |
| `timescaledb` | section | — | Settings for `backend = "timescaledb"`. The database needs the TimescaleDB extension, and the runtime creates the OpenOT hypertable. Allowed only with that backend, and needed with it when `enabled` is `true`. |

<!-- /settings -->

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

##### `[runtime.openot.persistence.sqlite]`

<!-- settings: runtime.openot.persistence.sqlite -->

| Setting | Kind | Default | Description |
| --- | --- | --- | --- |
| `path` | text | required | The SQLite database file. A relative path is in the runtime's files folder, normally the project folder. |

<!-- /settings -->

##### `[runtime.openot.persistence.postgresql]`, `.timescaledb` and `.sqlserver`

PostgreSQL, TimescaleDB and SQL Server take the same settings. PostgreSQL and TimescaleDB take
`tls = "require"`. SQL Server takes `require`, for encrypted TDS 7.4 over TLS 1.2, or `strict`,
for TDS 8.0's strict encryption, over TLS 1.3 where the server allows it (SQL Server 2022 and
later); Azure SQL is not implied by local SQL Server support. TimescaleDB needs the real
TimescaleDB extension, and the runtime creates the OpenOT hypertable.

<!-- settings: runtime.openot.persistence.postgresql runtime.openot.persistence.sqlserver runtime.openot.persistence.timescaledb -->

| Setting | Kind | Default | Description |
| --- | --- | --- | --- |
| `ca_cert_path` | text | required | The CA certificate, a PEM file, that signed the database server's certificate. A relative path is in the project folder. |
| `connection_url_env` | text | required | The name of the environment variable that holds the connection URL, which never goes in this file. |
| `schema` | text | required | The database schema the runtime uses: letters, digits and `_`, starting with a letter or `_`. |
| `tls` | text | required | How the connection uses TLS, which it must. PostgreSQL and TimescaleDB take only `require`. Values: **`"require"`**: The connection uses TLS. **`"strict"`**: TDS 8.0 strict encryption, for SQL Server only. |

<!-- /settings -->

##### `[runtime.openot.persistence.mysql]`

For MySQL and MariaDB, which are verified separately.

<!-- settings: runtime.openot.persistence.mysql -->

| Setting | Kind | Default | Description |
| --- | --- | --- | --- |
| `ca_cert_path` | text | required | The CA certificate, a PEM file, that signed the database server's certificate. A relative path is in the project folder. |
| `connection_url_env` | text | required | The name of the environment variable that holds the connection URL, which never goes in this file. |
| `database` | text | required | The MySQL or MariaDB database the runtime uses: letters, digits and `_`, starting with a letter or `_`. |
| `tls` | text | required | How the connection uses TLS, which it must. Values: **`"require"`**: The connection uses TLS, the only value. |

<!-- /settings -->

##### `[runtime.openot.persistence.influxdb3]`

The server's address and the token come from environment variables. The runtime writes the
records to a local SQLite spool first and delivers them to InfluxDB from there, in order.

<!-- settings: runtime.openot.persistence.influxdb3 -->

| Setting | Kind | Default | Description |
| --- | --- | --- | --- |
| `ca_cert_path` | text | required | The CA certificate, a PEM file, that signed the InfluxDB server's certificate. A relative path is in the project folder. |
| `database` | text | required | The InfluxDB database that receives the records. |
| `host_env` | text | required | The name of the environment variable that holds the address of the InfluxDB server. |
| `max_bytes` | whole number | required | The size limit of the spool, in bytes, greater than 0. A full spool makes persistence fault, so leave extra disk space for the write-ahead log. |
| `spool_path` | text | required | The local SQLite file that holds the records until InfluxDB has acknowledged them, which keeps them through an InfluxDB outage. A relative path is in the runtime's files folder, normally the project folder. |
| `token_env` | text | required | The name of the environment variable that holds the access token, which never goes in this file. |

<!-- /settings -->

Complete examples and operational semantics are in
[OpenOT Database Persistence](../../operate/openot-database-persistence.md).

### `[runtime.observability]`

<!-- settings: runtime.observability -->

| Setting | Kind | Default | Description |
| --- | --- | --- | --- |
| `alerts` | list of sections | no alerts | Alert rules. Each entry watches one recorded variable and raises an alert when it goes above or below a limit. |
| `enabled` | `true` or `false` | `false` | Whether the historian runs: it records variables, raises alerts and serves the metrics page. |
| `history_path` | text | `history/historian.jsonl` | The file that the historian appends its samples to, one JSON object per line; it reads the newest back at start. A relative path is in the runtime's files folder, normally the project folder. |
| `include` | list of texts | none | The variables to record in `allowlist` mode, as glob patterns on the variable's full name, such as `P1.LampOut` or `P1.*`. Needed when `mode` is `allowlist`. |
| `max_entries` | whole number | `20000` | The newest samples the historian keeps for queries. At least 1. |
| `mode` | text | `"all"` | Which variables are recorded. Values: **`"all"`**: Records every variable. **`"allowlist"`**: Records only the variables that match `include`. |
| `prometheus_enabled` | `true` or `false` | `true` | Whether the web server serves the runtime's metrics in Prometheus format at `prometheus_path`, which it does only when `enabled` is `true` here and the web server is on. |
| `prometheus_path` | text | `/metrics` | The URL path of the metrics page. Must start with `/`. |
| `sample_interval_ms` | whole number | `1000` | How often the historian samples, in milliseconds. At least 1. |

<!-- /settings -->

Validation constraints:

| Condition | Requirement | Example |
| --- | --- | --- |
| always | `sample_interval_ms >= 1` | `sample_interval_ms = 1000` |
| always | `max_entries >= 1` | `max_entries = 20000` |
| always | `mode` is `all` or `allowlist` | `mode = "allowlist"` |
| `mode = "allowlist"` | `include` must not be empty | `include = ["Main.Pressure"]` |
| always | `prometheus_path` must start with `/` | `prometheus_path = "/metrics"` |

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

#### `[[runtime.observability.alerts]]`

One table for each alert. It watches one variable that the historian records (above) and is
raised when the value goes above or below a limit:

```toml
[[runtime.observability.alerts]]
name = "HighPressure"
variable = "Main.Pressure"
above = 8.5
debounce_samples = 3
hook = "log"
```

<!-- settings: runtime.observability.alerts[] -->

| Setting | Kind | Default | Description |
| --- | --- | --- | --- |
| `above` | number | — | Raises the alert when the value goes above this number. Set `above`, `below` or both. |
| `below` | number | — | Raises the alert when the value goes below this number. Set `above`, `below` or both. |
| `debounce_samples` | whole number | `1` | How many samples in a row must breach the limit before the alert is raised. At least 1. |
| `hook` | text | no hook runs | What runs when the alert is raised or cleared: `log` writes a warning to the runtime log, an `http://` or `https://` address gets a POST with the event as JSON, and anything else is a file path, placed like `history_path`, that receives one JSON line per event. |
| `name` | text | required | The name of the alert. Not empty. |
| `variable` | text | required | The variable to watch, by the full name the historian records it under, such as `P1.Pressure`. It must be a recorded variable, so with `mode = "allowlist"` it must also match `include`. Not empty. |

<!-- /settings -->

The alert compares the recorded value as a number: a BOOL as 0 or 1, a time or a date as the number that the
historian records. A string, a character or an enumeration's value is recorded as text and breaches no limit, and so
does a name that the historian does not record, such as one that no `include` entry records in `allowlist` mode:
such an alert never fires. Letter case counts in `variable`. In VS Code, `variable` goes to the declaration of its
variable, and is underlined where the alert would never fire (see
[Editing them in VS Code](index.md#editing-them-in-vs-code)).

### `[runtime.opcua]`

<!-- settings: runtime.opcua -->

| Setting | Kind | Default | Description |
| --- | --- | --- | --- |
| `allow_anonymous` | `true` or `false` | `false` | Lets clients connect without a user name and password. |
| `enabled` | `true` or `false` | `false` | Starts the OPC UA server. Needs `allow_anonymous = true` or a `username` and `password`. |
| `endpoint_path` | text | `/` | The path of the endpoint URL. Must start with `/`. |
| `expose` | list of texts | — | The variables to publish, as glob patterns: a global by its name, such as `TankLevel`, or a program's variable as `Instance.Variable`, such as `App.Speed`. Absent or empty: every variable, up to `max_nodes`, globals first. |
| `listen` | text | `0.0.0.0:4840` | The address and port the server listens on, written `host:port`. Not empty. |
| `max_nodes` | whole number | `128` | The most variables the server publishes. At least 1. |
| `namespace_uri` | text | `urn:trust:runtime` | The namespace URI of the published variables. Not empty. |
| `password` | text | none | The password for `username`, stored in this file as written. Set it together with `username`. |
| `publish_interval_ms` | whole number | `250` | How often the server publishes new values, in milliseconds. At least 1. |
| `security_mode` | text | `"sign_and_encrypt"` | The message security mode. The case, `-` and `_` do not matter. Values: **`"none"`**: Messages are neither signed nor encrypted. Only with `security_policy = "none"`. **`"sign"`**: Messages are signed. **`"sign_and_encrypt"`**: Messages are signed and encrypted. Also written `SignAndEncrypt`. |
| `security_policy` | text | `"basic256sha256"` | The OPC UA security policy. The case, `-` and `_` do not matter. Values: **`"none"`**: No security. Only with `security_mode = "none"`. **`"basic256sha256"`**: Basic256Sha256. With `security_mode` `sign` or `sign_and_encrypt`. Also written `Basic256Sha256`. **`"aes128sha256rsaoaep"`**: Aes128_Sha256_RsaOaep. With `security_mode` `sign` or `sign_and_encrypt`. Also written `Aes128_Sha256_RsaOaep`. |
| `username` | text | none | The user name that clients log in with. Set it together with `password`. |

<!-- /settings -->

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

<!-- settings: runtime.opcua_client -->

| Setting | Kind | Default | Description |
| --- | --- | --- | --- |
| `config_path` | text | `opcua_client.toml` | The OPC UA client file with the connections and the nodes to read. A relative path is in the project folder. |
| `enabled` | `true` or `false` | `false` | Starts the OPC UA client connections described in `config_path` when the runtime starts. Needs that file. |
| `poll_interval_ms` | whole number | `250` | How often the background worker of each OPC UA client connection wakes, in milliseconds. At least 10. |

<!-- /settings -->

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

<!-- settings: runtime.enip -->

| Setting | Kind | Default | Description |
| --- | --- | --- | --- |
| `config_path` | text | `enip.toml` | The EtherNet/IP file with the connections and the points to exchange. A relative path is in the project folder. |
| `enabled` | `true` or `false` | `false` | Starts the EtherNet/IP connections described in `config_path` when the runtime starts. Needs that file. |

<!-- /settings -->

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

<!-- settings: runtime.s7 -->

| Setting | Kind | Default | Description |
| --- | --- | --- | --- |
| `config_path` | text | `s7.toml` | The S7 file with the CPUs and the points to read and write. A relative path is in the project folder. |
| `enabled` | `true` or `false` | `false` | Starts the S7 connections described in `config_path` when the runtime starts. Needs that file. |

<!-- /settings -->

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

<!-- settings: runtime.sockets -->

| Setting | Kind | Default | Description |
| --- | --- | --- | --- |
| `connect` | list of texts | none | The hosts and ports that the program's TCP clients may connect to and its UDP sockets may send to, each written `"<host>:<port>"`. The host is an IPv4 address; a network written with its first address and its prefix length, such as `10.0.1.0/24`, or `0.0.0.0/0` for every address; or a host name, in any case. A broadcast address is reached only through an entry that names it, and a multicast address never. |
| `listen` | list of whole numbers or texts | none | The local ports that the program's TCP servers may listen on and its UDP sockets may receive on: a port alone allows it on every interface, and `"<IPv4 address>:<port>"` only on the interface with that address. |

<!-- /settings -->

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
