### Fixed

- PLCopen motion: `MC_GearIn`, `MC_CamIn` and `MC_GearInPos` now move the slave in a program. They act on the
  axes that the single-axis blocks move: the master is read where `MC_MoveAbsolute` and the other moves put it,
  the slave is put where `MC_ReadActualPosition` and `MC_ReadStatus` read it, and it is in `SynchronizedMotion`
  from the coupling's start (PLCopen Part 1 §2.1). They kept an axis model of their own before, which only a test
  helper advanced, so the slave never moved.
- PLCopen motion: a coupling is refused on a slave that is Disabled, in ErrorStop or held by a stop, as a motion
  command is, and `MC_Power` off, `MC_Stop`, an axis error or a single-axis move on the slave end it
  (`CommandAborted`, or `Error` with the axis error). An aborting coupling aborts the slave's motion, and a
  buffered one waits for the slave's move or stop, and ends when an aborting command, `MC_Stop` or a power off
  clears the slave's buffer first. The coupled slave stays inside its software limits. The coupling blocks reset
  `Error`, `ErrorID` and `CommandAborted` when `Execute` falls, and a coupling block goes on moving its previous
  coupling after a new `Execute` that is refused, without feedback.
- PLCopen motion: `MC_GearIn` shows `InGear` from its first call, also while the master stands; before, it
  waited for the master to move, so a program that waited for `InGear` before starting the master never went on.
