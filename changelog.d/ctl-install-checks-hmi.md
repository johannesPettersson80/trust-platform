### Changed

- `trust-runtime ctl install` (`program.install`) checks the program against the bindings of the
  HMI that the runtime serves, as a deployment through `POST /api/deploy` does. A program that
  breaks bindings, those that the running program takes, is refused with `hmi_bindings_broken`,
  which names each binding by file, line and message, and nothing is written; before, it was
  installed, and the page showed those values as "not in running program". A problem that the
  HMI has already does not refuse it. `--accept-broken-bindings` installs it all the same and
  prints the bindings it breaks.
