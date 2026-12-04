### Fixed

- The web UI complete project's motor station no longer lets Start win over Stop, and its fault reset no longer
  clears the overload's latch while the overload is still on, which let the motor start into the overload. Stop and
  the fault now win over Start, Start and Reset act on a press, a held Start does not restart the motor, and the run
  hours count in `LREAL`, so they no longer stop growing at 128 h. Its buttons, contactor and fault lamp have
  addresses, and its safe state lists its two outputs instead of 26 it never had.

### Changed

- The web UI complete project's README walks through the motor station step by step: start, the overload and its
  latched fault, the reset and the stop, with the runtime's screen at `/hmi` and its browser IDE at `/ide`, and the
  values of a real run. The screen shows the run hours to three decimals.
