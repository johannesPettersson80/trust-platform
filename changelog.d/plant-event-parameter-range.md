### Fixed

- A plant event in `simulation.toml` that sets a parameter outside the range that its model gives it, such as a
  `time_constant_s` of 0, refuses the file when it loads, with the plant, the event's time, the parameter and its range.
  Such a file loaded, and the plant faulted only when the event acted, partway through a run.
