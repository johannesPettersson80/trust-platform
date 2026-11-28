### Fixed

- The OSCAT example `crane_hoist_adapter_state`:
  - its OOP program set its state machine up again in every scan, so a fault vanished with its cause; it now sets
    it up once, and a fault holds until a reset given with its cause gone and no motion held (new input
    `ResetCommand`, `%IX0.5`);
  - lowering moved nothing: it now runs the hoist down and switches the new output `HoistDownOut` (`%QX0.3`);
    `HoistEnableOut` is now `HoistUpOut`;
  - the program now reads both drives' status and fault words (`%IW2` to `%IW8`), which only the tests gave it;
  - its classic controller lifted on through the upper limit, kept travelling or lowering after the button was
    released and never left a fault; it now runs the same states as the OOP controller;
  - both count the hoist's operating time with OSCAT's `ONTIME`, and the safe state switches the travel and the
    lowering outputs off as well.

### Changed

- The OSCAT example `crane_hoist_adapter_state` walks through both of its projects step by step, with the output of
  real test runs. The two short READMEs of its projects are gone.
