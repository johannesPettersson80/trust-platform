### Added

- `trust-runtime build` warns when the project's `runtime.toml` does not allow a socket block's
  address that the program writes as literals. The warning stands at the block's call and gives the
  sentence `ctl diagnose` gives for that refusal, with the entry to add, such as
  `[runtime.sockets] connect does not allow 10.0.0.7:4001; add "10.0.0.7:4001" to it.` The build
  goes on. With `--json` each warning is an issue with the code `sockets`, the file and the call's
  place (specification 49 §8 item 5).
