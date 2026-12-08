### Fixed

- The Agent API's `runtime.validate` (`trust-dev agent`) runs the checks of `trust-runtime validate --ci` and
  answers its report, warnings included. Its own partial copy refused a disabled I/O driver's parameters and
  accepted projects that the start refuses. Its `io_drivers` lists the enabled drivers only.
