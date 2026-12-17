### Fixed

- A free-running simulated resource (cycle interval 0) keeps its process time when its speed changes,
  while it is paused and through a warm or cold restart, and reports its achieved speed: its time
  advances with the wall clock at the speed in force instead of being the program's whole time
  multiplied by the current speed (specification 46 §6.1).
