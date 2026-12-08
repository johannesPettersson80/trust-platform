### Fixed

- PLCopen Motion: `MC_HomeDirect`, `MC_HomeAbsolute` and `MC_FinishHoming` home a Disabled axis without
  powering it and are refused in ErrorStop until `MC_Reset`, so an unpowered axis no longer becomes one that
  takes moves and a failed homing never reads as homed. The homing blocks report the axis error with which an
  abort ends their command.
