### Changed

- The Mitsubishi GX Works3 example counts the pulses of its `DIFU` and `DIFD` in `Rises` and `Falls`,
  and its README teaches step by step: a run whose input `trust-runtime ctl` writes, the one-scan
  pulse, the falling edge that `DIFD` sees at a cold start, and that every profile has `DIFU` and
  `DIFD`. Its old claim that they need the `mitsubishi` profile is gone.
