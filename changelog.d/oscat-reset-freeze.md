### Fixed

- OSCAT's `CTRL_PID`, and with it `PidController`, computes again after a reset, and `HEAT_METER` counts
  again: truST's port had lost the two lines that release their integrator's reset, so they froze after the
  first one.
