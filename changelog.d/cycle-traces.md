### Added

- Cycle traces. A runtime records its next cycles (`trace.record`), with its memory reserved first: each
  cycle's task activations, input and output images, `CURRENT_DT` readings and fault, and every change from
  outside between scans, by its source: the control link's writes and forces, `io.write`, a service's or an
  ADS client's writes, method calls, screens' commands, Control Studio's experiment writes, and what simulated
  plants and the mesh write. Variables are named as the debugger names them. A recording ends early when the
  resource stops, pauses, restarts, faults or changes online; `trace.read` serves the `.trusttrace` file in
  checked parts, and `trace.stop` ends it.
- `trust-runtime ctl record (--cycles <n> | --duration <t>) [--task <task>] [--out <file>]` records and saves
  a trace, checking every part, and Ctrl+C saves what it holds.
- An ESP32-C6 records and serves traces as a computer does, within the heap that its programs and an online
  change leave free; a recording that it cannot hold is refused with the bytes needed and available.
- A simulator replays a trace (`simulator.replay`): the recorded memory, inputs, tasks, times and outside
  changes, reporting the first cycle whose outputs or fault differ. A changed build takes the recorded values
  as an online change does, and the notes list what it could not carry over.
- `trust-dev replay <trace> [--project <path>]` replays a trace against the project as it is now (exit 0 when
  every cycle matches, 1 when one differs, 2 when it cannot replay), and
  `trust_sim::Replay::open(path)?.run(&project)?` does it in `cargo test`, so a commissioning trace becomes a
  test of the next change.
