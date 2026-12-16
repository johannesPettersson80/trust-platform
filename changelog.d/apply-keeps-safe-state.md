### Fixed

- Saving, enabling, disabling or removing an I/O connection in Devices & Connections, or applying it to
  the running runtime, no longer adds a safe state to an `io.toml` that has none. Before, it added
  `%QX0.0 = FALSE`, so every stop and fault of the runtime wrote that output although nobody had
  configured it. A stored safe state is now kept exactly as written, its comments among them.
