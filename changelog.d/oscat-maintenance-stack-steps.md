### Fixed

- The OSCAT example `maintenance_stack` pushed the same two work orders in every scan (the classic program filled its
  stack in 16 scans, the OOP one emptied and refilled it in each). Both now run a work-order desk: a work order is
  logged on the rising edge of its button, the newest is handed out first on the rising edge of "take next", 0 when
  none is waiting, and a seventeenth is refused and reported. New multi-cycle tests take the desk through a shift and
  fill it.

### Changed

- The OSCAT example `maintenance_stack` walks through both of its projects step by step, with the output of real
  test runs. The two short READMEs of its projects are gone.
