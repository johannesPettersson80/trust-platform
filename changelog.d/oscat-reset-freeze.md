### Fixed

- OSCAT's `CTRL_PID` never computed again after its first reset: it held the output it had before the reset for good,
  and so did the OSCAT OOP library's `PidController`, which wraps it, after `Reset`. `HEAT_METER` likewise counted
  nothing after its first reset. Upstream OSCAT clears their inner integrator's reset right after it resets it, but
  truST's port had lost those two lines, so the integrator kept the reset, since a function block keeps an input that
  a call leaves out. The lines are back, and new tests prove that the controller computes and the meter counts again
  after a reset, a held one included.
