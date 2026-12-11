# Config Files

| File | Use when | Main surface |
| --- | --- | --- |
| `runtime.toml` | runtime timing, web, control, ADS server, mesh, observability, retain | [runtime.toml](runtime-toml.md) |
| `io.toml` | I/O driver/backend and safe-state behavior | [io.toml](io-toml.md) |
| `ads.toml` | Beckhoff ADS client import of TwinCAT symbols into generated ST globals | [ads.toml](ads-toml.md) |
| `simulation.toml` | disturbances, couplings, injected faults, timing experiments | [simulation.toml](simulation-toml.md) |
| `trust-lsp.toml` | project settings, include paths, dependencies, vendor profile | [trust-lsp.toml](trust-lsp-toml.md) |
| runtime-cloud profile files | runtime-cloud fleet or site configuration | [Runtime Cloud Profiles](runtime-cloud.md) |
| vendor profile reference | exact accepted vendor profile values | [Vendor Profiles](vendor-profiles.md) |

## Editing them in VS Code

The truST extension colours every `.toml` file, so a file reads at a glance: section headings such as
`[runtime.mesh]` stand out in bold, and setting names, text, numbers, `true` and `false`, and comments each
have their own colour from your colour theme. `Ctrl+/` (`Cmd+/` on macOS) comments a line in or out with `#`.

Hover over a heading or a setting in `runtime.toml`, `io.toml` or `simulation.toml` to see what it is: its
full name, the kind of value it takes, whether the file must give it, what it does, its default and its
allowed values, and a link to the file's page here. The descriptions come from the runtime itself, so they
match what it reads. A value, a comment and a setting that the runtime does not accept, such as a misspelt
one, have no hover. In `io.toml`, a setting inside a driver's `params` is described by the driver that its
entry names, such as `unit_id` of a `modbus-tcp` driver, `broker` of an `mqtt` driver, `debounce_ms` of a
`gpio` input, `model` of an `ethercat` module, `frequency_hz` of a `pwm` output or `bitrate` of a `can` bus.
In `simulation.toml`, the settings inside a plant's `[plants.actuator]`, `[[plants.actuators]]`,
`[[plants.uncertainties]]` and `[plants.validity]` have no hover yet; the
[Simulation plant models](https://github.com/johannesPettersson80/trust-platform/blob/main/docs/specs/46-simulation-plant-models.md)
specification describes them. truST adds nothing else to the file, so another extension's formatting or
completion of TOML files works as before.
