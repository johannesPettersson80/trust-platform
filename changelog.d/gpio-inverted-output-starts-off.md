### Fixed

- On a computer, a GPIO output with `invert = true` and the default `initial = false` no longer switches on
  while the runtime starts. The driver made the line an output at its `initial` value without inverting it, so
  an active-low relay was on from the driver's start until the first cycle wrote the output. `initial` is now
  the output's value, which `invert` inverts like every value that the program writes, as on a
  microcontroller: a project that set `initial = true` on an inverted output to hold its line high at the
  start sets `initial = false` now. The sysfs backend also no longer drives a line low for a moment when it
  makes it an output that starts high.
