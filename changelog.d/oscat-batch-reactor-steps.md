### Fixed

- The OSCAT example `multi_product_batch_reactor` never worked its reactor: it bound a steam valve, a cooling valve and an
  agitator and wrote none of them; its steps waited on meaningless conditions, such as a controller output of at least
  0; its OOP check for a complete batch passed the polymer and base-wash batches at their first step; its programs set
  the reactor up again in every scan and fixed the hold and the sample at TRUE; and its factory handed a recipe out at
  the step where its last batch had ended. Both projects now run every recipe through the same steps, charge, heat,
  hold, sample and cool: full steam to 1 K below the recipe's temperature, a PI controller (OSCAT's `CTRL_PI`, the OOP
  library's `PiController`) to hold it, a hold timed while the product is within 2 K of it, the laboratory's release
  (`SampleOk` at `%IX0.6`) and the recipe's own checks, and full cooling to 40 °C, with the agitator at the recipe's
  speed. The OOP version writes the steps once, as a template method that each recipe extends. An alarm stops steam and
  agitator and opens the cooling fully until a reset (`%IX0.7`) once its cause has gone, and a new batch needs a new
  press of start. New multi-cycle tests run an acid batch on a played reactor, check a polymer sample and raise alarms,
  with every cycle from a simulation of the same scans.

### Changed

- The OSCAT example `multi_product_batch_reactor` walks through both of its projects step by step, with the output of
  real test runs. The two short READMEs of its projects are gone.
