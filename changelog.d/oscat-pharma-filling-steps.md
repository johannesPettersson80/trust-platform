### Fixed

- The OSCAT example `pharma_filling_builder_state` filled the same vial a second time while the start was held, and
  its OOP tests pinned that; it weighed a vial in the scan its fill ended, before the scale had settled; its fault
  state existed but nothing entered it; the classic project never left the complete or rejected state; its update
  took weight limits of its own instead of the checked recipe's; and the OOP program set the filler up in every scan,
  so it never filled. Both projects now start a fill only for a new vial, the rising edge of `VialPresent`, wait until
  a finished vial has left, weigh 300 ms after the fill, and stop the pump in a fault when a fill has not finished
  after 5 s, until a reset on a new input (`ResetCommand`, `%IX0.3`, with `FaultOut` on `%QX0.2`). New multi-cycle
  tests at the task's 50 ms fill a good and a light vial and let a fill time out, with every cycle worked out by hand.

### Changed

- The OSCAT example `pharma_filling_builder_state` walks through both of its projects step by step, with the output
  of real test runs. The two short READMEs of its projects are gone.
