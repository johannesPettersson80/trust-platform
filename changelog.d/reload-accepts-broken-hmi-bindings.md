### Added

- The online change of the terminal console and of the agent can accept the HMI bindings that the new program breaks: `/reload --accept-broken-bindings` in `trust-runtime ui`, and `accept_broken_bindings: true` with `runtime.reload` and `runtime.compile_reload` (also as MCP tools). The program then changes, and the console prints one line `broken <file>:<line>: <message>` for each binding, as `ctl install` does; the agent's result lists them. Without it, a runtime that serves an HMI refuses such a change, and the console shows the command that accepts.
