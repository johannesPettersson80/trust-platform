### Fixed

- PLCopen motion: a new `Execute` on a single-axis motion or parameter-write block whose buffered command had not
  started yet no longer stops the axis. The block forgot that command, which then held the axis's buffer for
  ever, so the block stayed `Busy`. The previous command now runs on without feedback, as PLCopen Part 1 §2.4.1
  describes, so a series of buffered moves on one instance runs every move, and a refused new `Execute` reports
  only its error while the previous command runs on. An aborting new `Execute` aborts the previous command
  without `CommandAborted` (Figure 21, Note 1).
- PLCopen motion: an `MC_MoveRelative` or `MC_MoveAdditive` that takes over a velocity move reports `Accelerating`
  in `MC_ReadMotionState` without `ConstantVelocity`, as `MC_MoveAbsolute` does; it reported both before.
