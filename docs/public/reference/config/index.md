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
