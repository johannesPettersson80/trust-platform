# `trust-runtime`

`trust-runtime` is the main operator/runtime CLI for truST. Developer and
automation workbench commands are moving to `trust-dev`; deprecated
`trust-runtime` aliases remain during the migration window and will not be
removed before 2026-10-05. Removing them requires a separate behavior-change
release note.

![Top-level `trust-runtime --help`](../../assets/images/terminal/runtime-help.gif)

*Figure:* The top-level `trust-runtime` command families as the binary reported
them before `new` was added; the table below lists `new`.

## Top-level Command Families

| Command | Purpose |
| --- | --- |
| [`run`](#run-and-play) / [`play`](#run-and-play) | start a runtime instance |
| [`simulate`](#simulate) | run a project's program and its simulation for a machine test, on a clock its test moves |
| [`ui`](#ui) | interactive terminal UI |
| [`ctl`](#control) | send control requests to a running runtime |
| [`new`](#new) | create a project folder with the files a new project starts from |
| [`identify`](#identify) | make a runtime show where it is by blinking its identify output |
| [`discover`](#discover) | search for devices: truST runtimes, ADS, Modbus TCP, MQTT, OPC UA, EtherCAT, GPIO and computers |
| [`check`](#check) | validate sources/config without writing a program image |
| [`build`](#build) | compile the project into the program image `program.tpi` |
| [`validate`](#validate) | validate project config + program image |
| [`hmi check`](#hmi-check) | check the project's HMI files against its program, for CI |
| [`hmi test`](#hmi-test) | compare every HMI page's look with its approved screenshot, for CI |
| [`hmi-password`](#hmi-password) | print the stored hash of an HMI user's password |
| [`test`](#test) | deprecated alias for `trust-dev test` |
| [`docs`](#docs) | deprecated alias for `trust-dev docs` |
| [`ads`](#ads) | Beckhoff ADS onboarding backend, symbol import, route artifacts, and validation |
| [`comm`](#communication) | offline communication schema, configuration, discovery, topology, and symbol browsing |
| [`plant`](#plant) | the plant configuration of a stopped project, for trusted local tools |
| [`plcopen`](#plcopen) | PLCopen import/export/profile |
| [`siemens`](#siemens) | Preview a project, check SCL and export an offline draft |
| [`registry`](#registry) | package registry workflows |
| [`fleet`](#fleet) | offline fleet manifests and sibling runtimes |
| [`setup`](#setup) | initialize system I/O config |
| [`ide`](#serve-browser-ide) | serve the browser IDE |
| [`config-ui`](#serve-browser-ide) | deprecated alias for `ide` |
| [`agent`](#agent) | deprecated alias for `trust-dev agent serve` |
| [`commit`](#commit) | deprecated alias for `trust-dev commit` |
| [`wizard`](#wizard) | create a new project folder |
| [`deploy`](#deploy-and-rollback) / [`rollback`](#deploy-and-rollback) | versioned deployment and rollback |
| [`bench`](#bench) | communication/runtime benchmark surfaces |
| [`conformance`](#conformance) | deterministic conformance suite runner |
| [`completions`](#completions) | generate shell completions |
| [`toolchain`](#toolchain) | the compiler toolchain that builds programs: `status`, `install`, `bundle` |
| [`firmware`](#firmware) | install truST's firmware on a chip through the chip's own boot loader: `install` |
| [`tls`](#tls) | make the certificate of a runtime's `tls://` control endpoint: `generate` |
| [`computer`](#computer) | install, update and remove truST on a Linux computer over SSH: `install`, `update`, `remove` |

## Entry-point and Error Contract

The top-level parser accepts `--verbose` before or after a subcommand. When a
subcommand is not recognized, the CLI computes a bounded edit-distance
suggestion against every shipped top-level command, ignoring global flags when
identifying the mistyped command. Suggestions are emitted only when the best
command is at most two single-character edits away; distant inputs receive the
normal usage error without an invented recommendation.

Errors returned to the top-level entrypoint exit with status 1 outside `--ci`
mode after printing the stable `Error:` prefix and any applicable configuration
tip. Commands with a documented machine contract, including `check`, may exit
directly with their stable command-specific status. In `--ci` mode, returned
errors use the documented command-aware CI exit classes for configuration,
build, test, timeout, and internal failures.

## Common Commands

### New

```text
Usage: trust-runtime new --parent <FOLDER> --name <NAME> [--rust | --rust-first] [--force] [--json]
```

`new` creates the project folder `<FOLDER>/<NAME>` with the files that a new
truST project starts from: `src/Main.st`, `src/config.st`, `trust-lsp.toml`,
`runtime.toml`, `io.toml`, `.vscode/launch.json`, `.vscode/settings.json` and
`.gitignore`. The `runtime.toml` names no control endpoint, so the runtime uses
the platform default, and `.gitignore` lists `/.trust-runtime/`, the folder that
holds the endpoint file, and `/build/`, the folder the project's builds write.

Two flags start the project with Rust POUs instead (specification 48 RU-51). The
command writes each start's generated Structured Text too, so the project builds
as it is created, with the toolchain alone:

- `--rust` writes those files and a Rust crate in `rust/`: `rust/Cargo.toml` and
  `rust/src/lib.rs` with the function block `FILTER_EMA`, an exponential moving
  average, which `src/Main.st` calls, and its declaration in
  `src/generated/rust_pous.st`.
- `--rust-first` writes a Rust-first project, whose crate is the project:
  `Cargo.toml`, `src/lib.rs` with the program `MAIN`, `trust.toml` with the
  resource, a 10 ms task and the program instance, the generated
  `src/generated/trust/rust_pous.st` and `configuration.st`, and the same
  `runtime.toml`, `io.toml`, `trust-lsp.toml` and `.vscode/` files, with the
  simulator's launch on the generated configuration. It writes no `src/Main.st`
  or `src/config.st`.

Both name the crate's package after the project, pin `trust-plc` to this
release's version, and write `rust-toolchain.toml`: the Rust version of the
toolchain bundle, the devices' targets and `rust-src`, so that your own rustup
gives rust-analyzer and `cargo test` the same compiler. Their `.gitignore` also
lists the folder where your own cargo builds the crate.

The name is trimmed and must be one plain folder name on every platform. It must
not be empty or `.` or `..`, and must not contain `/`, `\`, a drive prefix or
another character that Windows refuses (`: * ? " < > |` and control characters).
It must not end with a dot, and must not be a device name that Windows reserves
(`CON`, `PRN`, `AUX`, `NUL`, `COM1` to `COM9`, `LPT1` to `LPT9`, with or without an
extension). An existing folder that is not empty is refused unless `--force` is
given. With `--force`, the scaffold files are overwritten and every other file in
the folder is kept. An existing `.gitignore` is always kept; it only gains each
of the start's lines that it lacks: the `/.trust-runtime/` line when no line
ignores that folder yet.

With `--json`, success prints
`{"project":"<absolute folder>","focus":"<absolute folder>/src/Main.st"}`, where
`focus` is the crate's source for a Rust start (`rust/src/lib.rs` or
`src/lib.rs`). A
refused or failed request prints `{"error":{"code":"<code>","message":"<text>"}}`
and exits 1. The codes are:

| Code | Meaning |
| --- | --- |
| `name` | the name is not one plain folder name on every platform (see above) |
| `exists` | the folder exists, is not empty, and `--force` is not given |
| `not-directory` | the folder, or its parent, exists and is not a folder |
| `io` | a folder or file could not be read or written |

Without `--json`, success prints `Created project <absolute folder>`. A failure
prints the message with the `Error:` prefix and exits 1.

### Check

```text
Usage: trust-runtime check [OPTIONS]
```

`check` validates required `runtime.toml` and `io.toml`, optional
`simulation.toml`, `ads.toml` and `opcua_client.toml`, the source/dependency
layout, and compilation without writing a program image. It reads
`simulation.toml` as the runtime reads it when it starts, so a plant that the
simulation refuses, such as one whose command source is neither an address nor
a program variable, fails the check with the code `config.simulation` instead
of the start. It runs the build's checks and code generation for
this computer's CPU and needs no compiler toolchain, unless the project has a
Rust crate with Rust POUs: then it reads the crate as the build does and checks
it with the toolchain's cargo (`cargo check`), and the crate's errors and
warnings are issues where they are, with `truST (rustc)` as their `source`, as
`build` reports them. A warning
leaves the check passed; without the toolchain such a project fails the check
with the code `toolchain`. It aggregates independent configuration and compile
issues in one response instead of stopping at the first failure.

`--json` and `--ci` emit response version 1 with `ok`, `status`, issue counts,
stable issue codes, and source/dependency lists. Each compiler diagnostic is
one issue with its code (`E101`), `severity`, `message`, `file`, and where it
is: `line`, `column`, `end_line`, `end_column`, 1-based, columns counted as the
editor and `trust-lsp check` count them (UTF-16 code units). Each construct that
the build does not compile yet is one issue with the code `compile`, at the
`file`, `line` and `column` of its first token when the build knows them; the
check goes on after one, so it reports every such construct of the statements
and bodies it reaches, in the order of their places. Configuration or
source-layout errors exit 10; compile errors exit 11. A successful check exits 0
and never writes a program image.

When `runtime.toml` sets `[runtime.identify] output`, `check` also makes the
load check of `run` on the program the sources compile to: a program that uses
the identify output is the issue `config.identify` (exit 10), with the same text
`run` prints.

### Build

```text
Usage: trust-runtime build [OPTIONS]
```

Primary options:

- `--project`
- `--sources`
- `--ci`
- `--json`
- `--target`
- `--emit-source`

The default source root is `<project>/src`; relative `--sources` values are
resolved from the project. A successful build writes the program image
`program.tpi` and its deployment record `deployment-record.bin` into the
project, and its report to `build/build.json`. `--target` builds for a device
(`esp32c6`, `stm32u5a9`), a CPU (`x86_64`, `aarch64`, `armv7`, `riscv32imac`,
`thumbv8m`) or a Rust target triple instead, and writes
`build/program.<triple>.tpi` and `build/deployment-record.<triple>.bin`;
`--emit-source` keeps the generated Rust crate in the build folder. The first
build that needs the compiler toolchain installs it. A failed source,
dependency, or compile step preserves any existing artifact. `--ci` and `--json` print the
build report: response version 1 with the target, whether the image is a debug
image, the image and record paths, the image's size, the signing key, and the
memory figure. Sources with errors, or constructs the build does not compile
yet, print, instead of the error text, a failed response whose `issues` are the
compiler's diagnostics or those constructs, one issue each, as `check` reports
them.
Build failures exit 11 with `--ci`, and 1 otherwise.

Every build also writes `build/install.<triple>.bin`, the container that
`trust-runtime ctl install` sends. A computer's module is built for the Linux
target of its CPU on every operating system, so the names read
`x86_64-unknown-linux-gnu` or `aarch64-unknown-linux-gnu` on Windows and macOS
too: the module is freestanding and calls nothing of the operating system
(specification 44 §4.4).

### Validate

```text
Usage: trust-runtime validate [OPTIONS] --project <PROJECT>
```

Primary options:

- `--project`
- `--ci`

`validate` makes the same checks as `run` makes when it loads the project, so a
project it accepts is a project `run` accepts. That includes the identify load
check: with `[runtime.identify] output` set, a program that uses the output, an
`io.toml` that maps the GPIO line, or an output beyond the output image is
refused with the error `run` prints.

### Run and Play

```text
Usage: trust-runtime run [OPTIONS]
Usage: trust-runtime play [OPTIONS]
```

`run` starts a runtime of the project in the foreground: it builds the program
image when the project has none, loads it and runs the resource until the
process ends, on Ctrl+C, SIGTERM or `trust-runtime ctl shutdown --exit`. `play`
starts the same runtime for everyday use: it finds the project folder, creates
a default project in the folder that `--project` names when it holds none, and
in a terminal opens an interactive console.

Options of both:

- `--project`: the project folder.
- `--restart`: `cold` (the default) or `warm`, how the resource starts.
- `--simulation`: run with the project's simulation (`simulation.toml`), and
  `--time-scale` (1 and above, 1 by default) to run it faster than real time.
- `--paused`: start paused, so that no scan runs until
  `trust-runtime ctl resume`.
- `--install-toolchain`: install the compiler toolchain without asking when the
  build needs it and none is installed, as a script or CI needs ([The Compiler
  Toolchain](../../start/compiler-toolchain.md)).
- `--verbose`: show the details of the start.

`run` alone takes `--config` and `--runtime-root`, a configuration entry file
and the root folder of the sources in development mode. `play` alone takes
`--console` and `--no-console`, which force the interactive console on (in a
terminal) or off, and `--beginner`, which limits the console's controls.

```text
trust-runtime run --project ./my-plc
trust-runtime run --project ./my-plc --restart warm --paused
trust-runtime play --project ./my-plc --simulation --time-scale 8
```

### UI

```text
Usage: trust-runtime ui [OPTIONS]
```

`ui` is a terminal UI that monitors and controls a running runtime through its
control endpoint. `--project` names the project whose `runtime.toml` gives the
endpoint and the token, found from the current folder when omitted;
`--endpoint` (`tcp://host:port` or `unix://path`) and `--token` override them.
`--refresh` sets how often it reads, in milliseconds (250 by default),
`--no-input` makes it read-only, a monitor, and `--beginner` limits its
controls to Play, Stop, Download and Debug.

```text
trust-runtime ui --project ./my-plc --no-input
```

### Wizard

```text
Usage: trust-runtime wizard [OPTIONS]
```

`wizard` creates a new project folder with guided questions in the terminal, in
the folder that `--path` names, by default the current one; `--start` starts
the runtime once the folder is written. `trust-runtime new` creates a project
without questions ([New](#new)).

```text
trust-runtime wizard --path ./my-plc --start
```

### Completions

```text
Usage: trust-runtime completions <SHELL>
```

`completions` prints the completion script of `trust-runtime` for a shell,
`bash`, `elvish`, `fish`, `powershell` or `zsh`, to the standard output. Write
it where your shell loads completions, for example for bash:

```text
trust-runtime completions bash > ~/.local/share/bash-completion/completions/trust-runtime
```

### Deploy and Rollback

```text
Usage: trust-runtime deploy [OPTIONS] --project <PROJECT>
Usage: trust-runtime rollback [OPTIONS]
```

`deploy` copies the project folder that `--project` names into a versioned
deployment root, `--root` (the current folder by default), as a new version
named by `--label` (`project-<timestamp>` by default), and makes it the active
one; `--restart` gives the restart mode after the deployment, `cold` or `warm`.
`rollback` makes the previous version of `--root` active again. The root keeps
the active and the previous version; [Deploy And
Rollback](../../operate/deploy-rollback.md) describes its files and when to roll
back.

```text
trust-runtime deploy --project ./my-plc --root ./deploy-root
trust-runtime rollback --root ./deploy-root
```

### Setup

```text
Usage: trust-runtime setup [OPTIONS]
```

`setup` writes this computer's system I/O configuration, `/etc/trust/io.toml`
(`--path` names another file), with its drivers detected. `--mode` chooses how:
`browser`, a setup page, `cli`, questions in the terminal, or `cancel`.
`--access local` serves the setup page on this computer only, opened as
`localhost` or `127.0.0.1`, and `--access remote` on the network, behind a
token valid for `--token-ttl-minutes`; `--bind` and `--port` set its address.
The setup page refuses requests from other sites' pages. `--project` names
the project the setup is for, `--dry-run` shows the plan without writing,
`--driver` overrides the detected driver, `--backend` the GPIO backend (libgpiod
or chardev by default, sysfs on legacy hosts), and `--force` overwrites an
existing system configuration.

```text
trust-runtime setup --mode cli --dry-run
```

### HMI Password

```text
Usage: trust-runtime hmi-password [OPTIONS]
```

`hmi-password` reads a password from the standard input and prints the hash that
an HMI user's `password` stores in `[[runtime.web.hmi.user]]` of `runtime.toml`
(specification 39 §12.8): PBKDF2-HMAC-SHA256 with its iteration count and a
random salt, never the password itself. `--iterations` sets the count, at least
10000 and 600000 by default. The HMI Builder's **Add user…** writes the same
hash. For the throwaway password `not-a-real-password` with `--iterations
10000`, it printed:

```text
pbkdf2-sha256:10000:Yrfdf9GzjQWNHOUGgmNedw:FDTIayzvJ1J0wJpmP4a-_ScXHAqxP8sdNEWAgdEBAOU
```

```toml
[[runtime.web.hmi.user]]
name = "anna"
role = "operator"
password = "pbkdf2-sha256:600000:<salt>:<hash>"
```

### Discover

```text
Usage: trust-runtime discover [OPTIONS]
```

`discover` searches for devices, truST runtimes, ADS, Modbus TCP, MQTT, OPC UA,
EtherCAT, GPIO and computers, as the Discover pane of Devices & Connections
does, and prints what it finds by source.

- `--only`: search only these sources, one or several, comma-separated or
  repeated: `trust_runtime`, `ads`, `modbus_tcp`, `mqtt`, `opcua`, `ethercat`,
  `gpio`, `serial`, `usb`, `bluetooth`, `computer`.
- `--host` (repeatable) and `--cidr`: a known address, a host name or an IP
  address with an optional port, and an IPv4 subnet of at most `/24` to search.
- `--deadline-ms`: how long the search may take, 1 to 60000 ms, 10000 by
  default.
- `--confirm-fieldbus`: confirms an EtherCAT scan, `ethercat` or
  `ethercat:<adapter>`, which runs only when confirmed.
- `--endpoint` and `--token`: run the search inside the runtime at that control
  endpoint, a chip on USB (`serial:///dev/ttyACM0`) too, instead of on this
  computer.
- `--project`: use the choices that the project's Discover pane remembers
  (`.trust-runtime/devices.toml`); `--show-ignored` shows the devices it
  ignores, and `--compare` compares the search with the project's configured
  devices instead of listing what it found.
- `--json`: one JSON object per line, such as
  `{"count":0,"event":"source","id":"modbus_tcp","state":"found"}`.

```text
trust-runtime discover --only modbus_tcp,opcua --cidr 192.168.1.0/24
```

### Conformance

```text
Usage: trust-runtime conformance [OPTIONS]
```

`conformance` runs the cases of the deterministic conformance suite in
`--suite-root`. `--filter` runs the cases whose ids contain a text (in any
case), `--output` writes a JSON summary, and `--update-expected` refreshes the
expected results from the current runtime's behaviour. `--device` with
`--target` (`esp32c6`, `stm32u5a9`) runs the runtime cases on a device on its
serial port, or through a `tcp://<host>:<port>` bridge to that port: each case
is compiled for the target and run there.

```text
trust-runtime conformance --suite-root ./conformance --output ./conformance/reports/local.json
```

### Fleet

```text
Usage: trust-runtime fleet <COMMAND>
```

`fleet` keeps an offline fleet: sibling runtime projects under a fleet root
(`--fleet-root`), listed in its `fleet.toml`.

- `fleet runtime add` scaffolds a runtime project under the root and registers
  it; `fleet runtime start` starts a registered project as a managed background
  process, `stop` stops it through its control endpoint, and `status` and `logs`
  report on it.
- `fleet list` lists the runtimes that `fleet.toml` registers (`--json`).

[Fleet Rollout And Templating](../../operate/fleet-rollout-and-templating.md)
walks through a fleet.

```text
trust-runtime fleet runtime add --fleet-root ./fleet --name cell-1 --template simulate --json
trust-runtime fleet list --fleet-root ./fleet --json
```

### Registry

```text
Usage: trust-runtime registry <COMMAND>
```

`registry` keeps a package registry of truST libraries: `init` creates a
registry root, `publish` publishes a project into it, `download` fetches a
bundle from it, `verify` checks its payloads' digests against their metadata,
`list` lists its packages, and `profile` prints its API contract and metadata
model. [Package Registry](../../develop/package-registry.md) works an example
through.

```text
trust-runtime registry init --root ./registry
trust-runtime registry publish --registry ./registry --project ./my-lib --version 0.1.0
```

### Plant

```text
Usage: trust-runtime plant serve --project <PROJECT>
```

`plant serve` is the stopped-project plant session of the VS Code extension
(specification 47 §20.7): it reads one control request a line on the standard
input and answers each on the standard output, on the plants of the project's
`simulation.toml`, without starting the program or a listener. It is for trusted
local tools; the extension's plant editor runs it.

### Bench

```text
Usage: trust-runtime bench <COMMAND>
```

`bench` measures the runtime: `project` a real project's cycle latency and
throughput, `init` its start and first cycle, `t0-shm` the T0 shared-memory
link's latency and overruns, `mesh-zenoh` the mesh's publish, subscribe and
query latency and jitter, and `dispatch` the runtime cloud's dispatch latency.
[Benchmarks](../benchmarks.md) gives the baselines.

```text
trust-runtime bench project --project examples/plcopen_motion_single_axis_demo --watch g_motion_demo_completed_sequences --output json
trust-runtime bench t0-shm --samples 2000 --output json
```

### Firmware

```text
Usage: trust-runtime firmware install [OPTIONS] --chip <CHIP> <FOLDER>
```

`firmware install` installs truST's firmware on a chip on USB through the chip's
own boot loader: the first install, which needs no truST on the chip. Its
folder is the release's firmware folder for the chip, with `bootloader.bin`,
`partitions.bin` and `firmware.bin`; `--chip` names the chip (`esp32c6`),
`--port` its USB serial port, found by the chip's USB identity when it is the
only one, and `--reset-settings` also erases the chip's device settings and
pairings, so that it boots without a control token, pairing tokens or network.
Later updates go over the control connection, `trust-runtime ctl firmware`
([Control](#control)); [Install And Update truST On A
Chip](../../hardware/chip-install-and-update.md) walks through both.

```text
trust-runtime firmware install --chip esp32c6 ./trust-firmware-esp32c6
```

### TLS

```text
Usage: trust-runtime tls generate [OPTIONS] --project <PROJECT>
```

`tls generate` makes the certificate of a runtime that another computer reaches at a `tls://`
control endpoint ([Control](#control)). It makes a new ECDSA P-256 key and a self-signed certificate
for it, valid for ten years from the day before it is made, that names the computer's host name,
`localhost` and each address that `--address` gives, once for each address; an address is an IPv4 or
IPv6 address. It writes `.trust-runtime/tls/cert.pem` and `.trust-runtime/tls/key.pem` in the
project, the key readable by its owner alone on Unix-like systems, and it makes the project's
`.gitignore` list the `.trust-runtime` folder, as the commands that make a project do. It refuses to
replace either file that exists unless `--force` is given. It prints the certificate's SHA-256 sum,
64 lowercase hexadecimal digits, on a line of its own, and says everything else on the error output:
a client pins that sum with `ctl --cert-sha256`, and the sum lets it trust this certificate and no
other.

```text
trust-runtime tls generate --project ./my-plc --address 192.168.7.2
```

`runtime.toml` names the files, and the endpoint and the control token that every request on it
needs:

```toml
[runtime.control]
endpoint = "tls://0.0.0.0:4850"
auth_token = "a token of your own"

[runtime.tls]
mode = "self-managed"
cert_path = ".trust-runtime/tls/cert.pem"
key_path = ".trust-runtime/tls/key.pem"
```

### Computer

```text
Usage: trust-runtime computer <install|update|remove> [OPTIONS] --ssh <USER@COMPUTER[:PORT]>
```

`computer install` installs a truST runtime on a Linux computer that you reach over SSH, such as a
BeagleBone or a Raspberry Pi. It signs in, checks the computer, sends the runtime package of this
release (downloaded, or the file that `--from` names, with the release's `SHA256SUMS` beside it),
installs it in `/opt/trust`, and starts the runtime as the service `trust-runtime@<name>`, with its
first project in `/var/opt/trust/<name>` and a `tls://` control endpoint. `--name` names the runtime,
`plc` when none is given; a further runtime on the same computer needs a name of its own. `--key`
names a private key file to sign in with. At the first connection the command shows the computer's
host-key fingerprint and asks you to confirm it. It asks for the password when no key works, and
then adds truST's own key to the computer, so that an update and a removal need no password.

Each step is a line on the error output. The command ends with the runtime's endpoint, its
certificate's SHA-256 sum and its control token on the output, the token only this once. It records
the endpoint with the sum in truST's known runtimes, so that `ctl` trusts the runtime's certificate
without `--cert-sha256` ([Control](#control)):

```text
trust-runtime computer install --ssh debian@192.168.7.2
trust-runtime ctl --endpoint tls://192.168.7.2:9901 --token <token> status
```

`computer update` switches every runtime of the computer to this release, and goes back to the
previous release when a runtime does not answer afterwards. `computer remove` removes truST's
services and releases; the projects and their retained values in `/var/opt/trust` stay unless
`--delete-projects` is given. With `--json` each step is one JSON line on the output and each answer
one JSON line on the input, as VS Code runs the command.

### Simulate

```text
Usage: trust-runtime simulate --project <PROJECT>
```

`simulate` runs the project's program and its simulation (`simulation.toml`) for a machine test,
which a test process starts (specification 48 RU-58). Its time moves only when
the test asks with `simulator.advance`, which runs a number of cycles or the cycles due within a
duration, so every run of a test gives the same result.

It answers the control protocol on its standard input and output, one JSON object per line each
way, as `trust-runtime ctl` sends it, and writes its log to standard error. It opens no endpoint and
takes no token: the process that started it is its only client. It starts no web server,
discovery, mesh or I/O driver, keeps retained values in memory, and ends when its input closes
(specification 11 §6.8.1, "Simulator for machine tests").

### HMI check

```text
Usage: trust-runtime hmi check [--project <dir>] [--json]
```

Runs the HMI Builder's checks over every HMI file of the project, for its own CI: the files
load, the assets the pages use are there, every binding resolves in the program with a
compatible type and direction, and every control is within the write policy of
`runtime.toml`. It compiles the program with its libraries first. Each problem prints as
`file:line: message`; any problem exits 1, a clean project exits 0 with
`HMI check passed: N files`. `--json` prints `{ "ok", "problems": [{ "file", "line",
"message" }] }`.

### HMI test

```text
Usage: trust-runtime hmi test [--project <dir>] [--update] [--chromium <path>]
```

Draws every HMI page in headless Chromium as the runtime display lays it out at the screen's
design size, with design samples in place of live values, and compares it with its approved
screenshot `hmi/screens/<page>.png`. A page whose look changed, or that has no approved
screenshot, fails the command (exit 1) and leaves its new look as
`hmi/screens/<page>.actual.png` to review; `--update` approves every page's new look. Chromium
is taken from `--chromium`, `CHROMIUM`, the usual names on the path, or Playwright's cache.

### Test

```text
Usage: trust-runtime test [OPTIONS]
```

This forwards to `trust-dev test` and prints a deprecation warning with the
2026-10-05 removal-not-before date.

Primary options:

- `--project`
- `--filter`
- `--list`
- `--timeout`
- `--output`
- `--ci`

### Docs

```text
Usage: trust-runtime docs [OPTIONS]
```

This forwards to `trust-dev docs` and prints a deprecation warning with the
2026-10-05 removal-not-before date.

Primary options:

- `--project`
- `--out-dir`
- `--format`

### Agent

```text
Usage: trust-runtime agent [OPTIONS] <COMMAND>
```

Compatibility subcommand:

- `serve`

This forwards to `trust-dev agent serve` and prints a deprecation warning with
the 2026-10-05 removal-not-before date.

### Communication

```text
Usage: trust-runtime comm <COMMAND>
```

`comm` operates through the same communication configuration and inspection
contracts used by the IDE without requiring a running PLC runtime. Successful
responses are JSON objects with a command-specific `schema_version`; `--json`
is accepted on every subcommand for explicit machine-readable invocation.

Subcommands:

- `schema` returns the available protocol configuration schema and can filter
  it with `--protocol`.
- `apply` validates `--params` as a JSON object and applies `add`, `edit`,
  `upsert`, `remove`, `disable`, or `validate` to project configuration files.
  For an I/O driver in `io.toml`, `edit` changes the instance that
  `--instance-id` selects and keeps it enabled or disabled; `upsert` adds or
  replaces an instance and writes it enabled, which turns a disabled instance
  back on; `disable` keeps an instance with `enabled = false`. An
  `--instance-id` that is not `<protocol>:<index>` is refused. A protocol set
  in `runtime.toml`, such as OPC UA or ADS, takes `enabled` from `--params`.
- `topology` projects configured hosts, runtimes, endpoints, and links from
  project files. Configured state is not reported as live connectivity.
- `discover` performs host-local, connect/read-only discovery. Candidate
  confidence distinguishes protocol proof from a likely endpoint or mere TCP
  reachability; write probes are not supported.
- `browse-symbols` reads a configured project, target, or cached ADS snapshot
  and returns the canonical tree/import response.
- `opcua-trust list|clear` lists or clears the server certificates that the OPC
  UA client trusts, in the certificate store of the project that `--project`
  names (`security/opcua/client-connections/` in the folder of its runtime
  files), or without `--project` in the store of the operations without a
  project. The answer names the store's folder (`pki_dir`).

Malformed `--params`, unreadable or invalid snapshot files, unknown protocols,
and configuration validation failures are returned through the normal
top-level error contract.

### Commit

```text
Usage: trust-runtime commit [OPTIONS]
```

This preserves `--project`, `--message`, and `--dry-run` while forwarding to
`trust-dev commit`. It prints a deprecation warning and will not be removed
before 2026-10-05; removal requires a separate behavior-change release note.

### ADS

```text
Usage: trust-runtime ads <COMMAND>
```

Every released `trust-runtime` has the ADS client and the ADS server: their build
features, `ads-wire` and `ads-server`, are on by default. A `trust-runtime`
built from source without them refuses the commands that need them, as below.

Current subcommands:

- `discover`: find or identify TwinCAT ADS targets from the current host.
- `browse`: connect to one or all configured ADS client connections in
  `ads.toml` and print the live symbol table.
- `doctor`: run the ADS connectivity Doctor from the current host.
  Supplying `--target-net-id` makes a known target a first-class path: the
  Doctor uses that AMS Net ID instead of requiring UDP identify to succeed.
  Supplying `--write-symbol`, `--write-type`, and `--write-value` together runs
  a guarded write probe that writes, reads back, restores, and verifies a safe
  writable PLC variable.
- `route-script`: generate PowerShell, StaticRoutes.xml, GUI, or removal
  route artifacts using explicit runtime-host identity values.
- `add-route`: send UDP AddRoute directly to the PLC. The TwinCAT password is
  accepted only through `--password-stdin`.
- `import-symbols`: authoring-only live symbol import that can dry-run generated
  `ads.toml`, snapshot, and ST files for VS Code/web diff review.
- `import`: generate deterministic ST globals from existing `ads.toml` and
  cached ADS symbol snapshots.
- `validate --offline`: compare generated ST against `ads.toml` and cached
  symbol snapshots without opening a PLC connection.
- `validate --live`: upload live TwinCAT symbols for each configured
  connection and compare the checked-in generated ST against the live target.
- `server status`: query `[runtime.ads_server]` status from a running runtime
  control endpoint.
- `server symbols`: list the runtime globals currently exposed as ADS symbols.
- `server doctor`: run the ADS server Doctor against the running runtime. The
  loopback self-test alone is not external-client proof; pass
  `--external-kind` and `--external-name` only after an independent client such
  as pyads has completed its smoke.
- `server route-script`: generate route artifacts for external ADS clients or a
  TwinCAT engineering station so they can reach the truST ADS server.

The normal customer workflow starts in the VS Code ADS panel or the runtime
host setup page at `/setup/ads`; the CLI is the scriptable backend. Common
authoring and offline-validation workflow:

```bash
trust-runtime ads import-symbols \
  --target 192.168.10.5 \
  --target-net-id 5.23.91.12.1.1 \
  --connection line1 \
  --out ads.toml \
  --gen src/generated/ads_generated.st

trust-runtime ads validate --offline \
  --config ads.toml \
  --snapshot ads/snapshots/line1.symbols.json \
  --generated src/generated/ads_generated.st
```

Live validation uses the configured ADS routes:

```bash
trust-runtime ads browse \
  --config ads.toml \
  --connection line1

trust-runtime ads validate --live \
  --config ads.toml \
  --generated src/generated/ads_generated.st
```

Live runtime ADS I/O is not started by these CLI commands. It is enabled by
`[runtime.ads]` in `runtime.toml`.

Offline `ads import` and `ads validate --offline` read `ads.toml` and cached
symbol snapshots without opening a PLC connection. Snapshot arrays are
canonicalized before generation so output is deterministic. Import creates
missing parent directories, reports `changed: false` when the generated file
already matches byte-for-byte, and refuses to replace different content unless
`--force` is present. Offline validation requires at least one snapshot and
reports generated-source drift with the first differing line.

Live discovery, browse, Doctor, guarded AddRoute, symbol import, and live
validation fail closed in a binary built without the `ads-wire` feature; they do
not synthesize discovery or hardware results and do not write generated files.
Human output summarizes the same report objects emitted by `--json`; machine
consumers should use `--json` rather than parse styled terminal text.

ADS server mode is enabled separately by `[runtime.ads_server]`. Common server
workflow:

```bash
trust-runtime ads server route-script \
  --route-name trust-runtime-line1 \
  --server-ip 192.168.77.10 \
  --server-net-id 192.168.77.10.1.1 \
  --format powershell

trust-runtime ads server status --project examples/communication/ads_server_basic
trust-runtime ads server symbols --project examples/communication/ads_server_basic
trust-runtime ads server doctor --project examples/communication/ads_server_basic
```

After an independent pyads smoke, attach that evidence to the Doctor report:

```bash
trust-runtime ads server doctor \
  --project examples/communication/ads_server_basic \
  --external-kind pyads \
  --external-name pyads-smoke
```

The ADS server proof ladder is intentionally split: loopback self-test, pyads
independent-client proof, and real TwinCAT engineering-station validation are
separate gates.

### PLCopen

```text
Usage: trust-runtime plcopen [OPTIONS] <COMMAND>
```

Current subcommands:

- `profile`
- `export`
- `import`

### Siemens

```bash
trust-runtime siemens plan --project examples/siemens_scl_v1 --json
```

`plan` reads a Structured Text project and lists the source profile,
declared task intervals and priorities, call order and resolved I/O paths.
Omit `--json` for text output. The example runs `P1` every 50 ms and
binds `%IX0.0` and `%QX0.0`. Expect `incomplete` with `missing_target`
when no target is assessed. The preview writes no files and contacts no device.

Inspect `application.function_blocks` for the counter's fields and operations.
The JSON shows which inputs the condition reads and which state each assignment
writes. An unsupported block reports a source byte range and a reason.
`application.programs` shows the calls and assignments inside each program
type. The example calls `Counter` with `Enable` bound to `Pulse`, reads
`Counter.Count` into `Total` and then tests whether `Total` is positive.
For a shared DINT, follow `write_global` and `read_global` to the declaration
in `application.shared_dints`. A local with the same spelling stays separate.
In `instance_layout.definitions`, each program or FB type lists its instances.
For example, `P1.Counter` belongs to `P1` even if `P2` uses the same code.
If the layout is unsupported, check its `field` and `reason`. The source
and schedule are still available.
Compare `bit_mappings` with the original `application.bindings`. The inventory
can identify a flat bit as `%I0.0` or `%IX0.0` for the same input. A second
path at that input raises `overlapping_bit`. Wider and hierarchical addresses
still need separate verification.
Where a bit has a unique matching `VAR_CONFIG` binding, its `origin` gives
the source file and UTF-8 byte range of that configuration entry.
Check `application.configuration_effects` for program retention,
initializers supplied by the configuration and program connections.
These settings can affect the result even when the program body is unchanged.
The preview describes the original ST. Export to TIA remains pending.

Add `--target FILE` to compare the declared and configured schedule with a
separate JSON inventory. To try the incomplete reference from a checkout, run

```bash
trust-runtime siemens plan --project examples/siemens_scl_v1 --target crates/trust-tia/tests/fixtures/pending.json --json
```

The sample leaves the interrupt number, priority, phase and partition unknown.
Inspect `deployment.task_overrides` and `schedule.findings` for configuration
differences and missing evidence. A consistent schedule alone cannot authorize export.

#### Check external SCL and export a draft

```bash
trust-runtime siemens export --draft --project examples/siemens_scl_v1 --out counter-draft --json
trust-runtime siemens check counter-draft/scl/FB_EdgeCounter.scl --json
```

`export` requires `--draft`, a project with deployment settings and a fresh
destination outside the project. It checks generated blocks together and
writes their exact source bytes, a call fragment, tag proposals and a review
manifest. `check` accepts one or more UTF-8 external sources and reports
errors by file, line and byte range. Include the declarations used by a
parent block or organization block in the same command. The source checks leave IEC and CODESYS
project settings unchanged. TIA compilation and timing verification remain
separate. See [the complete counter example](../../migrate/siemens.md).

### Control

```text
Usage: trust-runtime ctl [OPTIONS] <COMMAND>
```

Important control subcommands:

- `endpoint [--json]`
- `status`
- `health`
- `stats`
- `events [--limit N]`
- `faults [--limit N]`
- `read <path>...` (variables by their paths, one completed scan's values, each with its type;
  a Viewer may read, also in production)
- `io-read`
- `io-write`
- `io-force`
- `io-unforce`
- `restart`
- `install <container> [--restart cold|warm] [--accept-broken-bindings]` (any `--endpoint`,
  also `serial:///dev/ttyACM0`; a program that breaks bindings of the runtime's HMI, those that
  the running program takes, is refused with `hmi_bindings_broken`, naming them, and
  `--accept-broken-bindings` installs it all the same and prints them)
- `firmware <image> [--wait <seconds>]` (a chip's truST firmware, while its program is stopped)
- `record (--cycles <n> | --duration <t>) [--task <task>] [--out <file>]` (the resource's next
  cycles, saved as a cycle trace)
- `traffic <link> [--pcapng [<file>]]` (the bytes and events that a TCP or UDP block keeps,
  oldest first, a piece per line: its number, its time in UTC, its cycle, `in` or `out`, for a UDP
  datagram `from` or `to` its peer's address and port, its length and its bytes in hexadecimal and
  as text, or an event's members; with `--pcapng`, saved as a pcapng file for Wireshark, by default
  `traffic-<UTC date and time>.pcapng`; Engineer)
- `diagnose <link>` (a TCP or UDP block's link tested step by step: the name, the
  `[runtime.sockets]` entry, the route, a test connection to the port, which a UDP socket has none
  of, and the block's own connection, a line each, then the cause in one sentence; it ends with 1
  when a step failed; Engineer)
- `device-get`, `device-set <device.toml>`, `device-reset` (a chip's own settings: name, network,
  control token, time server, trusted keys; they apply at the chip's next boot)
- `shutdown [--exit]`
- `config-get`
- `config-set <key> <value>` (a value that begins with `[` or `{` is sent as the JSON
  it is; a key that takes effect only after a restart is named, with `runtime.toml`, which
  `config-set` does not write)

`shutdown` stops the program and leaves the runtime running in the Stopped state, with its
control server, web UI and other services; `restart cold` or `restart warm` starts the
program again. `shutdown --exit` also ends the runtime's process. Both need the Admin role. A
chip answers `--exit` as a plain `shutdown`, because its firmware never ends. The process also
ends on SIGINT or SIGTERM, and `trust-runtime fleet runtime stop` sends the exit.

One client at a time deploys to a runtime. A client that deploys can hold the runtime with the
control request `deployment.hold`. While it holds it, `install`, `firmware`, `restart` and
`device-reset` from every other client are refused with `deployment_held`: "another client is
deploying to this runtime: try again when its deployment has ended". `shutdown` is never refused.
The hold ends when that client starts its program or releases the hold, or 60 seconds after its
last request. An `install` or a `firmware` that runs while nobody holds the runtime holds it until
it has been answered, so a client that asks for the hold meanwhile is refused in the same way.

`firmware` updates a chip's truST firmware: the image goes into the firmware slot that does not
run, the chip restarts into it and runs it on trial until its boot is done, and the command waits
until the chip runs it. A firmware that does not finish its boot is rolled back by the chip's boot
loader, and the command says so. The first install on a chip that does not run truST yet goes
through the chip's own boot loader:

```text
trust-runtime firmware install --chip esp32c6 ./trust-firmware-esp32c6
trust-runtime ctl --endpoint serial:///dev/ttyACM0 shutdown
trust-runtime ctl --endpoint serial:///dev/ttyACM0 firmware ./trust-firmware-esp32c6/firmware.bin
```

A chip whose `device.toml` names a Wi-Fi network and sets a control token serves its control
connection on that network, by default on TCP port 9901, and `ctl` reaches it there with the token,
which the chip then also asks for on its USB port. `capabilities` reports the chip's address:

```text
# device.toml
[network.wifi]
ssid = "plant-net"
password = "the network's passphrase"

[control]
token = "a token of 16 to 128 characters"
```

```text
trust-runtime ctl --endpoint serial:///dev/ttyACM0 device-set device.toml
trust-runtime ctl --endpoint serial:///dev/ttyACM0 device-reset
trust-runtime ctl --endpoint tcp://192.168.1.50:9901 --token <token> status
```

`ctl write <path>=<value>...` writes variables as a service does (`variables.write`):
each value as JSON (`21.5`, `true`, `"pump"`), sent with the service's token from
`--token`, which must be an Engineer service token whose service's `writes` names each
path. The next cycle's start writes the set together; the command prints the reply.

`ctl record` records the resource's next cycles into a cycle trace and saves it as a
`.trusttrace` file (specification 48 RU-59). It records `--cycles <n>` cycles, with `--task
<task>` that task's `n` runs, or the cycles of `--duration <t>` of logical time, a duration such as
`500ms`, `2s` or `T#1m30s`. The runtime reserves the recording's memory first, and refuses a
recording it cannot hold, with the bytes it needs and the bytes it has. A chip records as a
computer does, within the free heap it keeps beside its program ([Supported
Chips](../../hardware/supported-chips.md)). The command writes the file to `--out`, by default
`trace-<UTC date and time>.trusttrace` in the current folder, and prints its cycles, why the
recording ended and its size. Ctrl+C ends the recording early and saves what it holds. It needs the
Engineer role.

```text
trust-runtime ctl --project ./my-plc record --cycles 500 --out pump.trusttrace
recorded 500 cycles (complete) to pump.trusttrace, 412032 bytes
```

`ctl fault-trace` saves the flight recorder's trace of the last fault as a `.trusttrace` file
(`[runtime.trace] flight_recorder` in `runtime.toml`, specification 48 RU-59), read and checked as
`ctl record` reads a recording. It writes the file to `--out`, by default
`fault-<UTC date and time>.trusttrace` in the current folder, and prints its cycles, why it ended
and its size. A runtime that keeps no fault's trace, because no fault has happened since it
started or because it keeps no flight recorder, ends the command with 1 and the reason. It needs
the Engineer role. A runtime with a folder of its files has also written the trace there, as
`traces/fault-<UTC date and time>.trusttrace`.

```text
trust-runtime ctl --project ./my-plc fault-trace --out pump-fault.trusttrace
saved the fault's trace of 1200 cycles (faulted) to pump-fault.trusttrace, 986432 bytes
```

`ctl faults` prints the newest faults, newest first, as `faults` lists them. A fault that the program
raised in a debug build also names where: its POU, its source file and the statement's line, as in
`{"type": "fault", "error": "division by zero", "pou": "Main", "file": "src/Main.st", "line": 17,
"time_ns": 5000000000}`. A fault from outside the program, a release build's fault, and the fault of a
program that a restart or an online change has replaced name no place.

`ctl service-token <name> --out <file>` creates the token a service signs in with
(`pair.service`), or replaces the one it has, and needs the Admin role. It writes
the token into `<file>`, with mode 0600 on Unix, making the file's folder when it is
missing, and prints `id=service-<name> role=<role> token_file=<file>`, never the
token. The role is `viewer` unless `--role operator` or `--role engineer` asks
for another. The token does not expire; running the command again replaces it.

`ctl --endpoint tls://<host>:<port>` reaches a runtime on another computer at its `tls://` control
endpoint ([TLS](#tls)); `<host>` is an address or a host name, and the token is sent as on a `tcp://`
endpoint on another computer: `--token`, then `TRUST_CTL_TOKEN`, then `[runtime.control] auth_token`
of `--project`. With `--cert-sha256 <64 hexadecimal digits>`, or the environment variable
`TRUST_CTL_CERT_SHA256`, the client trusts exactly the certificate whose DER bytes have that SHA-256
sum, in either case, and checks nothing else of it, and any other certificate is refused with `the
runtime's certificate is <sum>, not the expected <sum>; check the computer before you trust it`. A
sum of another shape is refused before the client connects. Without a sum the client pins the sum
that truST's known runtimes record for the endpoint: `tls/known_runtimes` in truST's data folder
(`~/.local/share/trust` on Linux, `~/Library/Application Support/trust` on macOS,
`%LOCALAPPDATA%\trust` on Windows), one line per runtime, `tls://<host>:<port> <sum>`, which an
install over SSH writes. Without that line either, the client verifies the certificate against the
computer's trusted root certificates and the host name, as HTTPS does.

```text
trust-runtime ctl --endpoint tls://192.168.7.2:4850 --token <token> --cert-sha256 <sum> status
```

`ctl --project <dir> endpoint` prints the endpoint that a client of the project
uses, and sends nothing to the runtime. With `--json` it prints
`{"endpoint","auth_token","cert_sha256","source","endpoint_file_skipped"}`, where `source` is
`endpoint_file`, `configured` or `default`, and `cert_sha256` is the certificate sum that the
endpoint file of a runtime at a `tls://` endpoint names, and `null` for every other endpoint. A
client of the project's own runtime at a `tls://` endpoint pins that sum, and connects to
`127.0.0.1` where the endpoint is `0.0.0.0`, and to `[::1]` where it is `[::]`. Every failure prints
`{"error":{"code":"<code>","message":"<text>"}}` and exits 1. The codes are
`no_project`, `invalid_argument`, `invalid_config`, `endpoint_file_invalid`,
`endpoint_file_unreadable`, `not_running` and `default_unavailable`; see
[runtime.toml](../config/runtime-toml.md#default-control-endpoint-and-the-endpoint-file).

![`trust-runtime ctl --help`](../../assets/images/terminal/ctl-help.gif)

*Figure:* The `ctl` command family and its subcommands for the scriptable
control API. The capture predates `ctl endpoint`.

### Identify

```text
Usage: trust-runtime identify [OPTIONS] --duration-s <DURATION_S>
```

`identify` makes a runtime show where it is: for the time asked it blinks the
output that the runtime's `runtime.toml` names in `[runtime.identify] output`
(an I/O address such as `%QX0.7`, or a GPIO line such as `gpio:17`) at 2 Hz. It
works in every state of the resource: running, paused, stopped or faulted. It
needs the Operator role.

Primary options:

- `--duration-s` (required): how long the runtime blinks, a whole number of
  seconds from 1 through 60.
- `--endpoint`: the control endpoint of the runtime, `tcp://host:port` or
  `unix:///path`.
- `--token`: the control token. Without it, `TRUST_CTL_TOKEN` is used.
- `--project`: a project folder whose `runtime.toml` gives the endpoint and the
  token that `--endpoint` and `--token` do not.

The command prints the runtime's result as one JSON line,
`{"identifying":true,"duration_s":10}`. A refused request is a command failure
that prints the runtime's error text and its error code: for example
`identify_not_configured` for a runtime without `[runtime.identify] output`
(a chip answers it too until its firmware drives an output), or
`identify_output_unavailable` when the output cannot be made ready.

### Toolchain

`toolchain` manages the compiler toolchain that builds programs (specification
44 §4.6); [The Compiler Toolchain](../../start/compiler-toolchain.md) walks
through it with its outputs.

- `status` names the toolchain that the tools use, where it is and its version,
  or that none is installed. With `--json` it prints one object: `installed`,
  `folder`, `source` (`TRUST_TOOLCHAIN` or `installed`) and `trust`, the
  version.
- `install` installs this release's toolchain bundle: the one beside the tools,
  as the VS Code extension carries it, else downloaded from the release and
  checked against its `SHA256SUMS`. `--from <file>` installs a bundle file
  instead, without the download. Every file is checked against the bundle's
  manifest before the toolchain is moved into place. With `--json` it writes one
  object per line: `download` (with `bytes` and `total`), `verify`, and
  `installed` (with `folder`) or `failed` (with `error`).
- `bundle <folder> <archive>` writes the bundle of this computer from a
  development toolchain folder (`scripts/native/build_toolchain_libraries.sh`).
  It refuses a folder whose compiler is one for another platform's computers,
  as `rustc -vV` names its host, and names both hosts.

```text
trust-runtime toolchain status --json
trust-runtime toolchain install --from trust-toolchain-linux-arm64.tar.gz
trust-runtime toolchain bundle ./dev-toolchain trust-toolchain-linux-x64.tar.gz
```

## Common Flows

### Build / validate / test

```bash
trust-runtime build --project ./my-plc --sources src
trust-runtime validate --project ./my-plc
trust-dev test --project ./my-plc --output json
```

### Start runtime

```bash
trust-runtime play --project ./my-plc
```

### Run agent API

```bash
trust-dev agent serve --project ./my-plc
```

`trust-runtime agent serve --project ./my-plc` remains a compatibility alias
during the product/workbench split. It will not be removed before 2026-10-05,
and removal requires a separate behavior-change release note.

![`trust-dev agent serve --help`](../../assets/images/terminal/agent-serve-help.gif)

*Figure:* The `agent serve` entrypoint and its current stable flags. This is the
CLI contract agents and wrappers should target first.

### Serve browser IDE

```bash
trust-runtime ide serve --project ./my-plc --listen 127.0.0.1:18080
```

`--project` defaults to the current directory and may name either one runtime
project or a workspace whose direct child directories are runtime projects. A
root-level `runtime.toml` is the primary runtime when present; otherwise the
first direct-child `runtime.toml` in lexical path order is primary. A malformed
selected runtime configuration stops startup. A directory with no runtime
configuration still starts with the neutral `config-ui` identity so the IDE's
Open Folder flow remains available.

The standalone control state loads the primary project's sources with the same
recursive, case-insensitive `.st`/`.pou` discovery and deterministic ordering
used by project builds, including configured local package dependencies.
Opening a `.pou` file in the web editor enables the same Structured Text
highlighting, formatting and navigation as opening a `.st` file. It
serves the IDE in `standalone-ide` mode with local authentication and does not
start a PLC scan cycle, discovery advertisement, or mesh transport. Runtime
operations that require an executing resource remain unsupported.

`trust-runtime config-ui serve` forwards to the same implementation and prints
a deprecation warning directing callers to `ide serve`.

## Related

- [Build, Validate, Test](../../operate/build-validate-test.md)
- [trust-dev CLI](trust-dev.md)
- [Agent API v1](../agent-api/v1.md)
- [runtime.toml](../config/runtime-toml.md)
- [ads.toml](../config/ads-toml.md)
