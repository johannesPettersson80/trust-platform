### Added

- Hovering a setting inside a plant's `[plants.actuator]`, `[[plants.actuators]]` or
  `[plants.validity]` in `simulation.toml` in VS Code shows what it does: the actuator's limits,
  rates, deadband, stiction, lag, installed characteristic and on-off switching, and the ranges in
  which the plant's model holds.
- The `simulation.toml` reference lists the settings of a plant's actuator and validity range.

### Fixed

- A simulated plant's actuator with a `characteristic_exponent` other than 1, or of kind `on-off`,
  is refused when it lacks `minimum` or `maximum`. Before, such a characteristic applied no number
  (NaN), and an `on-off` actuator without `minimum` could switch to -1.8e308.
