### Fixed

- PLCopen motion: a new `Execute` on a block whose buffered command had not started lets that command run on
  without feedback, as PLCopen describes, instead of forgetting it and staying `Busy` for ever, so a series of
  buffered moves on one instance runs every move.
- An `MC_MoveRelative` or `MC_MoveAdditive` that takes over a velocity move reports `Accelerating` without
  `ConstantVelocity`.
