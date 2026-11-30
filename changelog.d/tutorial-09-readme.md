### Changed

- Tutorial 09's README (`examples/tutorials/09_simulation_coupling`) teaches step by step from the command line: how
  its configuration binds the tank level and the high-level alarm to `%IW0` and `%QX0.0`, how the simulated I/O driver
  leaves the input to what you write, how `simulation.toml` makes the run a simulation whose time moves by exactly one
  cycle at each scan, where the alarm switches (off at 499, on at 500), and how a stop drives the alarm's output to its
  safe value while the variable keeps its last one. Its "Try it yourself" forces the input and adds a warning level.
