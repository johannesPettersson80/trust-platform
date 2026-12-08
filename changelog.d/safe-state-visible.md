### Fixed

- After a stop's or a fault's safe state, `io.read`, `io.list` and Live Values show the outputs as the safe
  state drove them, marked `"safe_state": true`, and the event `safe_state_applied` records each output, on a
  computer and a board alike; they showed the last scan's outputs.
- Tutorial 19 sets `[runtime.fault] policy = "safe_halt"`, which applies the safe state on a program fault,
  and verifies it.
