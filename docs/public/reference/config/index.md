# Config Files

| File | Use when | Main surface |
| --- | --- | --- |
| `runtime.toml` | runtime timing, web, control, ADS server, mesh, observability, retain | [runtime.toml](runtime-toml.md) |
| `io.toml` | I/O driver/backend and safe-state behavior | [io.toml](io-toml.md) |
| `ads.toml` | Beckhoff ADS client import of TwinCAT symbols into generated ST globals | [ads.toml](ads-toml.md) |
| `opcua_client.toml` | OPC UA client: nodes of OPC UA servers read into, and written from, ST globals | [opcua_client.toml](opcua-client-toml.md) |
| `simulation.toml` | disturbances, couplings, injected faults, timing experiments | [simulation.toml](simulation-toml.md) |
| `trust-lsp.toml` | project settings, include paths, dependencies, vendor profile | [trust-lsp.toml](trust-lsp-toml.md) |
| `fleet.toml` | the runtimes that this computer manages under a fleet root | [fleet.toml](fleet-toml.md) |
| `trust.toml` | a project's Rust crate, time budgets, services, and a Rust-first project's configuration | [trust.toml](trust-toml.md) |
| runtime-cloud profile files | runtime-cloud fleet or site configuration | [Runtime Cloud Profiles](runtime-cloud.md) |
| vendor profile reference | exact accepted vendor profile values | [Vendor Profiles](vendor-profiles.md) |

## Editing them in VS Code

The truST extension colours every `.toml` file, so a file reads at a glance: section headings such as
`[runtime.mesh]` stand out in bold, and setting names, text, numbers, `true` and `false`, and comments each
have their own colour from your colour theme. `Ctrl+/` (`Cmd+/` on macOS) comments a line in or out with `#`.

Hover over a heading or a setting in `runtime.toml`, `io.toml`, `simulation.toml`, `ads.toml`, `opcua_client.toml`,
`fleet.toml`, `trust.toml` or `trust-lsp.toml` to see what it is: its
full name, the kind of value it takes, whether the file must give it, what it does, its default and its
allowed values, and a link to the file's page here. The descriptions come from the program that reads the
file, the runtime or, for `trust-lsp.toml`, the language server and the runtime, each saying what it does with a
setting, so they match what each reads. A value, a
comment and a setting that the file does not take, such as a misspelt one, have no hover. In `trust-lsp.toml`,
a package's setting is named below the name that you give the package, such as `dependencies.MyLib.path`. In `io.toml`, a setting inside a driver's `params` is described by the driver that its
entry names, such as `unit_id` of a `modbus-tcp` driver, `broker` of an `mqtt` driver, `debounce_ms` of a
`gpio` input, `model` of an `ethercat` module, `frequency_hz` of a `pwm` output or `bitrate` of a `can` bus.
truST adds nothing else to the file, beyond the warnings that it reports for `trust-lsp.toml`, so another
extension's formatting or completion of TOML files works as before.
