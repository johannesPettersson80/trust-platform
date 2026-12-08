### Fixed

- OSCAT: `GEN_PULSE`, and with it `PulseGenerator`, is TRUE for `PTH` and FALSE for `PTL`, as upstream OSCAT;
  it swapped them, so `packaging_reject_pulse` and `wastewater_aeration` now pulse as written.
