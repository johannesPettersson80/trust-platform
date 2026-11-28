### Fixed

- The OSCAT example `shift_order_queue` queued and took the same two orders in every scan, and its OOP program
  emptied its FIFO in each; it also duplicated `production_queue`. Both projects now run a queue from which the
  line pulls its next order itself, as soon as it has none, that counts the orders waiting, flags a backlog at 8, and
  reports at the shift's end how many orders carry over, the one in progress included. New multi-cycle tests run a
  shift and build up a backlog.

### Changed

- The OSCAT example `shift_order_queue` walks through both of its projects step by step, with the output of real
  test runs. The two short READMEs of its projects are gone.
