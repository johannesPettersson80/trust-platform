### Changed

- A PID loop that Create PLC code writes tracks, in Auto, the equipment that it drives while the equipment
  does not follow it (an interlocked, manual or unreleased valve, a stopped or manual drive or heater), so it
  no longer winds up and takes over without a bump; in Manual the operator's output stands. Press Create PLC
  code again in a project with PID loops to take it.
- `Control.PID` runs a `Track` passed as `Auto` while a simulated plant holds its measurement through a `pid:`
  target, as Control Studio's model runs do, so Validate tests the controller of a tracking loop.
