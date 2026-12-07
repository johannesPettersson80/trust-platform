### Added

- The online change of the terminal console and of the agent can accept the HMI bindings that the new program breaks: `/reload --accept-broken-bindings` in `trust-runtime ui`, and `accept_broken_bindings: true` with `runtime.reload` and `runtime.compile_reload` (also as MCP tools). The program then changes, and the console prints one line `broken <file>:<line>: <message>` for each binding, as `ctl install` does; the agent's result lists them. Without it, a runtime that serves an HMI refuses such a change, and the console shows the command that accepts.

### Fixed

- The terminal console's answer panel grows with the rows that its text wraps to, up to its limit, and when an answer
  is longer than the panel it ends with `… <n> more lines` instead of cutting the rest unseen. A long refusal no
  longer hides the line after it.
