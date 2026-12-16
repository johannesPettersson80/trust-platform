### Fixed

- The terminal console shows a setting that the runtime does not report as `--`. It showed values
  that the runtime never reported: the web address `127.0.0.1:8080` and the web login `off` for a
  chip, which serves no web interface, and for an answer without them the log level `info`, the
  watchdog as disabled, the fault policy `warn`, the retain mode `off` and the control mode `ro`.
