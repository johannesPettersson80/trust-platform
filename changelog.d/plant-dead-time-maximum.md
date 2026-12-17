### Fixed

- A simulated `first_order_dead_time` or `integrator_dead_time` plant whose dead time a `set_parameter` event or a
  `parameter` uncertainty raises now takes the commands of that dead time. The plant kept its commands only for the
  dead time that `[plants.parameters]` gave, so once the run was longer than that, a longer dead time found no command
  and the model took `initial_delayed_input` in its place, without an error.

### Added

- `dead_time_max_s` in the `[plants.parameters]` of a delayed plant: the longest dead time that its commands are kept
  for, such as the longest that an uncertainty on a conveyor's dead time may reach. Where it is left out, it is the
  longest dead time that the file sets, in `dead_time_s` or in an event. A dead time above it faults the plant, naming
  both values, and an event above it refuses the file.
