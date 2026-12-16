### Fixed

- A `[physics]` joint of `simulation.toml` turns at its `velocity_rad_per_s` in simulation time, whatever
  the scan interval, and a `time_scale` above 1 speeds it up: each scan takes every whole `step_ms` step
  of the time since the previous scan, as the plants do. Before, each scan took one step, so a joint
  scanned every 100 ms with the default `step_ms` of 10 turned ten times slower than its velocity. More
  steps after one scan than `max_plant_substeps_per_cycle` are a simulation fault, and a restarted
  runtime turns its joints from the time that it continues from.
