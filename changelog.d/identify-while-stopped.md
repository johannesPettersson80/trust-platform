### Fixed

- `identify` on a stopped or paused PLC blinks its output over the outputs that the devices hold. After
  a stepped scan of a stopped PLC, which drives no device, the next blink handed that scan's outputs to
  the real ones (specification 11 §6.8.1).
