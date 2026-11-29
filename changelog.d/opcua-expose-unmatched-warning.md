### Added

- The runtime and `trust-runtime validate` warn of each `[runtime.opcua] expose` pattern that matches no variable the
  OPC UA server can publish, such as a misspelt or a stale name, which until now published nothing without a word. Once
  the server has read the program's variables, the runtime logs the warning event `opcua_expose_unmatched` with the
  pattern; `validate` prints a `warning:` line before `Project ok` and lists the event's data under `warnings` in its
  `--ci` report. The project still starts.
