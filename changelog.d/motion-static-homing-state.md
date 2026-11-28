### Fixed

- PLCopen Motion: `MC_HomeDirect`, `MC_HomeAbsolute` and `MC_FinishHoming` no longer take a Disabled axis to
  Standstill or an axis out of ErrorStop. As PLCopen Part 5 allows, they home a Disabled axis without power: they
  set the position and the homed flag and leave it Disabled. In ErrorStop they are refused until `MC_Reset`, so a
  failed homing never reads as homed. One that aborts a motion ends it at once, at Standstill. `MC_FinishHoming`'s
  relative move needs power, and a pending axis error ends it with that error. The homing blocks now report the
  axis error with which an abort ends their command, not `CommandAborted`. Before, the three passed through
  Homing to Standstill from any state, so that an unpowered axis became one that took moves.
