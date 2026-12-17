### Fixed

- A simulated `integrator_dead_time` plant needs its `dead_time_s`, as specification 46 says: a `simulation.toml` without
  it is refused with the key's name. Such a plant ran as a plain integrator, with no dead time, so a delay left out by
  mistake went unnoticed. Give the delay, or use the `integrator` model for none. A `first_order_dead_time` plant without
  `dead_time_s` still has no dead time.
