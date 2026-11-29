### Fixed

- The OSCAT example `silo_loading_composite_mediator` checked a fixed order of silos in every scan, so its diverter
  swung to the first silo the moment it asked, in the middle of another silo's load, with nothing to purge the line;
  a full silo was ready again as soon as it fell below 90 %; and the OOP program set the system up in every scan.
  Both projects now give a free line to the emptiest silo that asks and is not full, stop the feeder and purge the
  line for 10 s before the route is free when a silo is full or stops asking, and keep a silo full from above 90 %
  until it is below 85 % (OSCAT's `HYST`, the OOP library's `HysteresisSwitch`). A new output drives the feeder
  (`%QX0.4`), and the safe state stops it as well as the blower. New multi-cycle tests fill two silos one after the
  other and drop a request mid-load, with every cycle worked out by hand.

### Changed

- The OSCAT example `silo_loading_composite_mediator` walks through both of its projects step by step, with the
  output of real test runs. The two short READMEs of its projects are gone.
