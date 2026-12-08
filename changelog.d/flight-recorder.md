### Added

- A flight recorder: with `[runtime.trace] flight_recorder = <n>` in `runtime.toml` a runtime always keeps its
  last `n` to `2n` cycles and, when the resource faults, keeps them as the fault's trace (`trace.read
  {"trace": "fault"}`) until the next fault. Its memory is reserved at the start; without it the resource
  starts without a recorder and logs `runtime_trace_memory`. A chip keeps one too, from its deployment record.
- `trust-runtime ctl fault-trace [--out <file>]` saves the last fault's trace, and a runtime started on a
  project also writes it to `traces/fault-<UTC date and time>.trusttrace`.
