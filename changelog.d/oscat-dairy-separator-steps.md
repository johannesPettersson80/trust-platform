### Fixed

- The OSCAT example `dairy_separator_adapter_state` read its Siemens drive's running from bit 10 of the PROFIdrive status
  word ZSW1, which only says that a comparison speed is reached, so a bowl spinning up read as stopped; it opened the
  CIP valve at rest, its OOP version stopped the drive to clean, and its classic program opened the discharge and CIP
  valves straight from the requests, in every state; it could never leave its fault state, nor stop with the start
  command; neither program had an output to run the drive; its OOP adapters reported a run command as the drive
  running, and its OOP program set the separator up in every scan, so it never got past spin-up. Both projects now read
  running at bit 2 and a fault at bit 3 of both makers' words, run the drive through a new output (`%QX0.3`) in
  spin-up, production, discharge and cleaning, clean only at full speed with the feed closed, stop when the start
  command goes off, and keep the cause of a fault in the fault code until a reset (`%IX0.4`) once the cause has gone,
  after which a new press of start is needed; the safe state closes the valves and drops the run command. New
  multi-cycle tests play a Siemens and an ABB drive through spin-up, production, discharge, cleaning, a stop, a
  vibration, a loss of speed and a trip, with every value worked out by hand.

### Changed

- The OSCAT example `dairy_separator_adapter_state` walks through both of its projects step by step, with the output
  of real test runs. The two short READMEs of its projects are gone.
