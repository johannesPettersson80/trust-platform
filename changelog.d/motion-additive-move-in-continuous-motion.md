### Fixed

- `MC_MoveAdditive` started while the axis is in ContinuousMotion adds its distance to where the axis stands, as
  PLCopen Part 1 §3.7 asks. It added it to the target of the continuous move that it aborted, or of a move that an
  `MC_MoveVelocity` had aborted before the move ended. `docs/PLCOPEN_DECISIONS.md` records from which position each
  relative move counts (checklist G478).
