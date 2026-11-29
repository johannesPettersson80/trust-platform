### Fixed

- The OSCAT example `kiln_dryer_decorator_strategy` passed a bad moisture reading on unfiltered, so one reading
  outside 0 to 100 % went to the drying profile clamped to 100 % and set the heat to its maximum; its classic project
  had no filter at all; and the OOP program built its measuring chain in every scan. Both projects now smooth a good
  reading over 1 s and keep the last good value while a reading is bad, the OOP program builds the chain once, and
  the safe state sets the heat to 0. A new multi-cycle test puts a step and a bad reading through the chain, with the
  values worked out by hand.

### Changed

- The OSCAT example `kiln_dryer_decorator_strategy` walks through both of its projects step by step, with the output
  of real test runs. The two short READMEs of its projects are gone.
