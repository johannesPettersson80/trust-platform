### Fixed

- PLCopen Motion: a motion command issued while the axis is Disabled ends with `mcERR_NotPowered`, and one in
  ErrorStop with `mcERR_InvalidState`, as PLCopen requires; the virtual axis moved and left those states.
  `MC_HomeDirect`, `MC_HomeAbsolute` and `MC_FinishHoming` still work without power, and the homing blocks
  reset `Done`, `Error` and `CommandAborted` when `Execute` falls.
