### Changed

- `trust-runtime ctl install` checks the program against the bindings of the HMI that the runtime serves, as
  `POST /api/deploy` does: a program that breaks bindings is refused with `hmi_bindings_broken`, naming each
  by file and line, and nothing is written. `--accept-broken-bindings` installs it anyway and lists them.
