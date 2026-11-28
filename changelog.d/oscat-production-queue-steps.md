### Fixed

- The OSCAT example `production_queue` queued and started the same order in every scan, and its OOP program emptied
  its FIFO in each. Both now run an order queue: an order is queued on the rising edge of its release button, the
  oldest waiting order starts on the rising edge of "start next", 0 when none is waiting, and a seventeenth is
  refused and reported. New multi-cycle tests take the queue through a shift and fill it.

### Changed

- The OSCAT example `production_queue` walks through both of its projects step by step, with the output of real test
  runs. The two short READMEs of its projects are gone.
