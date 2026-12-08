### Added

- `MC_Constants.mcERR_AxisChanged` (16#0106): a homing block refuses a new `Execute` on another axis while its
  command still runs on the first, as CODESYS and Beckhoff do.

### Fixed

- A homing block (`MC_StepAbsoluteSwitch`, `MC_StepLimitSwitch`, `MC_StepBlock`, `MC_StepReferencePulse`,
  `MC_StepDistanceCoded`, `MC_HomeDirect`, `MC_HomeAbsolute`, `MC_FinishHoming`) that gets a new `Execute`
  while its command runs lets that command run on, as PLCopen requires, instead of forgetting it and staying
  `Busy` for ever; buffered steps run in turn. A step keeps its `Execute`'s inputs and axis, a buffered
  `MC_FinishHoming` takes its dynamics when it starts, and a refused `Execute` shows only its own error.
