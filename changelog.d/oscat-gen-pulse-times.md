### Fixed

- OSCAT: `GEN_PULSE` swapped its high and low times: with `PTH := T#150ms` and `PTL := T#500ms` its output was
  TRUE for 500 ms and FALSE for 150 ms. It is now TRUE for `PTH` and FALSE for `PTL`, as upstream OSCAT's, and so
  is the OSCAT OOP library's `PulseGenerator`, which is built on it. The examples `packaging_reject_pulse` (a reject
  pulse of 150 ms) and `wastewater_aeration` (2 s of aeration, 3 s of pause) now pulse as they are written.
