### Fixed

- PLCopen Motion: `MC_Stop` now aborts the on-going move and the moves buffered behind it (`CommandAborted`),
  and while the axis is in Stopping an aborting motion command is refused with `mcERR_InvalidState`, as PLCopen
  Part 1 §3.3 requires, while a buffered one waits and starts once the stop is released (Table 4). A second
  `MC_Stop` is accepted, and the axis stays in Stopping until the last held stop is released. Switching the power
  off aborts a held stop, which reports `CommandAborted`, and an axis error while stopping takes the axis to
  ErrorStop at once. Releasing a stop no longer takes an axis that went to ErrorStop in the meantime out of it
  without a reset. Before, the move went on during the stop and any block could move the stopping axis. The
  gallery starter's copy of the library has the fix too.
