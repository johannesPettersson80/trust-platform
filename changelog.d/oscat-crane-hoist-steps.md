### Fixed

- OSCAT example `crane_hoist_adapter_state`: a fault holds until a reset (`%IX0.5`), lowering runs a new
  output `HoistDownOut` (`%QX0.3`, and `HoistEnableOut` is now `HoistUpOut`), the program reads the drives'
  status words, and the classic controller stops at the upper limit and when a button is released.
