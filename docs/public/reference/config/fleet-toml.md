# `fleet.toml`

`fleet.toml` lists the runtimes that this computer manages under a fleet root, the folder that holds
the file. `trust-runtime fleet runtime add` scaffolds a runtime project under the root and registers it
here; `trust-runtime fleet list` lists the registered runtimes, and `fleet runtime start`, `stop`,
`status` and `logs` manage one by its name. A fleet root without `fleet.toml` has no registered
runtimes.

The new project has a small program of its own, `src/main.st`, and a `trust-lsp.toml`, so that the editor
checks it apart from a project that the fleet root lies in. In VS Code, **Open program** in the runtime's
panel opens it.

In VS Code, the Devices & Connections panel shows the runtimes of the chosen project's fleet root, and
hovering a heading or a setting of `fleet.toml` shows what it does.

## Minimal Example

`trust-runtime fleet runtime add --fleet-root ./fleet --name cell-1 --template simulate` writes:

```toml
[[runtime]]
name = "cell-1"
path = "cell-1"
control_endpoint = "tcp://127.0.0.1:9900"
web_port = 18080
```

It gives the new runtime the first free control port from 9900 and the first free web port from
18080 that no other runtime of the fleet uses (`--control-port` and `--web-port` choose them), and
writes the same endpoint and port into the runtime's own `runtime.toml`.

## `[[runtime]]`

One entry per runtime. An entry must give every key.

| Key | Type | Notes |
| --- | --- | --- |
| `name` | string | The runtime's name, which the fleet commands take with `--name`: ASCII letters, digits, `-` and `_`. The fleet keeps the runtime's process ID and log as `<name>.pid` and `<name>.log` in the folder `.trust-runtime` of the fleet root. |
| `path` | string | The runtime's project folder, which holds its `runtime.toml`: relative to the fleet root, or absolute. |
| `control_endpoint` | string | The endpoint through which the fleet commands start the runtime's program, stop the runtime and ask its state, with the control token of its `runtime.toml`: `tcp://` with a loopback address and a port, or on Linux and macOS `unix://` with a socket's path. It is the runtime's `[runtime.control] endpoint`. |
| `web_port` | integer | The port of the runtime's web UI, the port of its `[runtime.web] listen`. `trust-runtime fleet list` shows it. |

## Rules

The fleet commands refuse a manifest that breaks one of these rules:

- Each name is used once.
- `path` is not empty.
- A `tcp://` control endpoint uses a loopback address, such as `127.0.0.1`.
- Each port of the fleet, of a `tcp://` control endpoint or of a web UI, is used once, and none is 0.

Keep `control_endpoint` and `web_port` the same as in the runtime's `runtime.toml`: the fleet commands
reach the runtime only through the endpoint in `fleet.toml`.

## Related

- [`trust-runtime fleet`](../cli/trust-runtime.md#fleet)
- [Fleet Rollout And Templating](../../operate/fleet-rollout-and-templating.md)
- [runtime.toml](runtime-toml.md)
