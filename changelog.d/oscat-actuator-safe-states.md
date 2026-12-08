### Fixed

- Thirteen OSCAT example projects left actuator outputs without a safe state, so a stop or a fault left them
  as they were. Each has one now, chosen by practice (drives, heaters, valves and diverters off; a cleanroom's
  supply damper and a frost-protected heating valve open), and a test checks every OSCAT actuator output.
