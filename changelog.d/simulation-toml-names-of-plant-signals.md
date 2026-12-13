### Added

- In VS Code, a plant's command sources and feedback targets in `simulation.toml` that name a
  program variable, and the controller after a feedback target's `pid:`, now show the hover of what
  they name and go to its declaration (`F12`), and a rename in the program renames them
  (specification 25 §12.6). Each one with which the plant would fault at its first publish is
  underlined as an error: a name that names nothing, a variable whose value the plant does not
  convert (only an integer, a bit string, `REAL` or `LREAL`), and after `pid:` what is no instance
  of the Control library's `PID`, or a `PID` without the simulation members `HeldMeasurement` and
  `MeasurementHeld`.
