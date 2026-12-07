### Added

- `MC_Constants.mcERR_AxisChanged` (16#0106). While a command that a homing block started still runs on one axis,
  the block refuses a new `Execute` on another axis with it, as CODESYS and Beckhoff refuse an axis reference that
  changes while a command runs. The command on the first axis runs on, and the block takes a command on the new
  axis once it has ended.

### Fixed

- A homing block (`MC_StepAbsoluteSwitch`, `MC_StepLimitSwitch`, `MC_StepBlock`, `MC_StepReferencePulse`,
  `MC_StepDistanceCoded`, `MC_HomeDirect`, `MC_HomeAbsolute`, `MC_FinishHoming`) that gets a new `Execute` while its
  command is still on-going lets that command run on without feedback (PLCopen Part 1 §2.4.1), instead of forgetting
  it, which held the axis in Homing and left the block `Busy` for ever. A series of buffered homing steps on one
  instance now runs every step in turn, also when the new `Execute` is refused.
- A homing step keeps the inputs of its `Execute` while it waits and runs (Part 1 §2.4.1), instead of reading its
  switch mode, direction, limits and set position of the moment.
- A buffered `MC_FinishHoming` takes its acceleration, deceleration and jerk when it starts, and not only when it
  starts at once.
- A homing block whose new `Execute` is refused for an invalid input, a buffer mode or a grouped axis shows only that
  error, instead of the previous command's `Busy` beside it and that command's `Done` later.
- A homing command runs on the axis of its `Execute`, with that axis's reference signal, also when its block's
  `Axis` input changes while it runs.
