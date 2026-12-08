### Added

- The online change of the terminal console and of the agent can accept the HMI bindings that it breaks:
  `/reload --accept-broken-bindings` in `trust-runtime ui`, and `accept_broken_bindings: true` with
  `runtime.reload` and `runtime.compile_reload`; each broken binding is listed.

### Fixed

- The terminal console's answer panel grows with its wrapped text and ends a longer answer with `… <n> more
  lines` instead of cutting it unseen.
