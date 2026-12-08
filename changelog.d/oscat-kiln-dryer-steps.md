### Fixed

- OSCAT example `kiln_dryer_decorator_strategy` smooths a good moisture reading and keeps the last good value
  while a reading is bad, where one bad reading set the heat to its maximum; its safe state sets the heat to
  0.
