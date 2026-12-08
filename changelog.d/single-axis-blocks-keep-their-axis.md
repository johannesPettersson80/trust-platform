### Fixed

- The single-axis motion blocks keep each command on the axis of its `Execute`. A block whose `Axis` input changed
  while its command waited or ran followed the command on the new axis, where it ended the command as aborted or took
  another block's command of the same number for its own. It now follows, starts and ends the command on its first
  axis, and refuses a new `Execute` on another axis with `mcERR_AxisChanged` (16#0106) while that command still runs,
  as the homing blocks do. `MC_Stop` releases the axis that it holds instead of the axis of its last call.
