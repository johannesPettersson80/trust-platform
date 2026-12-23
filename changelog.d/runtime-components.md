### Added

- `trust-runtime ctl capabilities` lists the components of the runtime with their versions (`components`): the board
  I/O that it drives, the control connection, Live Values, debugging, program loading, traces and, on a computer, the
  web pages, the OPC UA and ADS servers, the historian and the others. A chip lists what its firmware holds, which its
  chip file names too.

### Changed

- A program whose configuration uses board I/O, debugging or a flight recorder that the runtime does not hold is
  refused before it is installed or started, with the name of the component: "the program needs pwm, which the device
  does not implement". On macOS and Windows a project with an `analog`, `counter` or `pwm` driver gets this message
  in place of the driver's own.
- The deployment record that `trust-runtime build` writes has version 5, which lists the parts of a runtime that the
  program needs. This release reads the records of earlier ones; an earlier release refuses one of version 5.
