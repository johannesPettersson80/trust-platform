### Added

- A device's `status` reports the target's kind and the speed words as trust-runtime does:
  `simulated`, `simulation_only_io`, `simulation_achieved_time_scale`, `simulation_speed_text` and
  `simulation_speed_behind` (specification 46 §6.1 item 6).
- The shared resource loop runs a program on simulation time when its platform asks for it, with
  trust-runtime's rules: one exact step per scan, scans paced at the speed, time held through a
  pause and continued by a restart, and the speed changed with `config.set` from the next scan
  (specification 46 §6.1).
