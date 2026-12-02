### Changed

- Tutorial 12's README (`examples/tutorials/12_hmi_pid_process_dashboard`) teaches step by step from the command line
  and the screen at `/hmi`: how its program models the transfer scan by scan, how setpoints, deviations and alarms work,
  where each alarm switches, which alarm the message names first, and why a command written to the simulated driver
  stays on. Its screen is titled **Tank transfer**: the folder's "PID" stands for the P&ID tags of its pump and valves,
  and the tutorial has no PID controller.

### Fixed

- Tutorial 12's pressure trend ended at 6 bar, so it cut off a pressure spike, which reaches 6.748 bar with the bypass
  open and 8.8 bar without it; its range now reaches 10 bar.
