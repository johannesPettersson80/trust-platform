### Added

- `trust-sim` calls a method between two cycles, as a screen's command does: `plant.call("Main.Heating",
  "Plant.ISequence", "Start", Inputs::new().with("Setpoint", 21.5))`.
