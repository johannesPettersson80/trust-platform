# Compile, Validate, Reload / Hot Reload

This is the public hot-reload path for truST: diagnose first, then rebuild, then
reload only when the project is clean enough to run.

## For automated tools

The preferred machine-facing loop is:

1. `workspace.write`
2. `lsp.diagnostics`
3. `lsp.format`
4. `runtime.compile_reload`

`runtime.compile_reload` is the one-call repair loop because it:

- collects diagnostics
- blocks on errors
- builds the program image `program.tpi` when diagnostics are clean
- sends the image with `bytecode.reload` to the runtime control endpoint, which
  changes the running program online

## Example JSON-RPC Session

```bash
cat <<'EOF' | trust-dev agent serve --project ./examples/memory_marker_counter
{"jsonrpc":"2.0","id":1,"method":"workspace.project_info","params":{}}
{"jsonrpc":"2.0","id":2,"method":"lsp.diagnostics","params":{}}
{"jsonrpc":"2.0","id":3,"method":"runtime.compile_reload","params":{}}
EOF
```

Important result fields:

- `errors`
- `warnings`
- `issues`
- `runtimeStatus`
- `runtimeMessage`
- optional `build`
- optional `reload`

Current `runtimeStatus` values are:

- `ok`
- `skipped`
- `error`

## When reload is skipped

Reload is intentionally blocked when diagnostics contain errors. That keeps
agents and editors from pushing an obviously broken program into a live
runtime. In other words, hot reload is guarded by diagnostics instead of
replacing the running program with a broken one.

## When the change breaks HMI bindings

A runtime that serves an HMI refuses an online change whose program no longer has a variable
that the HMI shows. The refusal names each binding by file, line and message, and the running
program stays as it was. Where you see it depends on the client:

- the agent's `runtime.reload` returns the refusal as its error;
- `runtime.compile_reload` returns `runtimeStatus: "error"`, with the refusal in its
  `runtimeMessage`, `Reload failed: …`;
- the terminal console shows the refusal and the command that accepts the broken bindings;
- the control request `bytecode.reload` answers with the error code `hmi_bindings_broken`.

To change the program anyway, send the reload again with `accept_broken_bindings: true`
(`runtime.reload` and `runtime.compile_reload` take it as a parameter, and the console as
`/reload --accept-broken-bindings`). The result then lists the broken bindings, and the HMI
shows them as "not in running program" until you deploy the HMI updated for the new program.

## When the change breaks a link

The runtime's links name variables of the program: the MQTT mappings of `io.toml`
and the points of `s7.toml`, `enip.toml`, `ads.toml` and `opcua_client.toml`. A
runtime refuses an online change whose program no longer has such a variable, or
gives it a type that the link does not take, and the running program goes on with
its links. The refusal says which one:

```text
the changed program does not fit the runtime's links: s7.toml: connection 'press1':
point 'speed': the program declares no global 'speed'
```

Keep the variable, or change the link's file first and restart the runtime with
both. A change that fits needs nothing: every link goes on with the changed
program's variables, without a new connection. A `DINT` in place of the `INT` that
an MQTT mapping names takes the larger values from the change on. An EtherNet/IP
point is the exception: its type is the tag's, so another type needs a restart.

## When the change removes an input or an output

The devices of `io.toml` and a board's lines go on. An output whose variable the changed
program no longer has keeps its level, on or off, until a stop or a fault gives it its value of
`[[io.safe_state]]`, or the runtime starts the program anew. Switch an output off in the
running program before you remove it.

## Editor Path

Humans usually take the same loop through:

- VS Code diagnostics
- formatting
- truST sidebar, Live Values, and debugger

The point is the same even when the transport differs:
one consistent path from edit to validated running state.

## Related

- [Agent Quickstart](../start/agent-quickstart.md)
- [Build, Validate, Test](build-validate-test.md)
- [Agent API v1](../reference/agent-api/v1.md)
