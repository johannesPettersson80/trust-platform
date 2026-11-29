### Fixed

- OSCAT's `CTRL_PID` never computed again after its first reset: it held the output it had before the reset for good,
  and so did the OSCAT OOP library's `PidController`, which wraps it, after `Reset`. `HEAT_METER` likewise counted
  nothing after its first reset. Both called their inner integrator with `RST := TRUE` in a reset and left `RST` out
  of the next calls, as upstream OSCAT does, and a function block keeps an input that a call leaves out. Both now pass
  `RST` in every call, and new tests in the OSCAT core fixture prove that the controller computes and the meter counts
  again after a reset.
