### Changed

- The OSCAT example `energy_normalization` walks through both of its projects step by step, with the output of
  real test runs. Its calorie test expected 4,184 J to be 1,000 cal to within 1 cal, which let a thermochemical
  calorie pass where OSCAT's `ENERGY` uses the International Table calorie, 4.1868 J; it now checks 4,186.8 J to
  within 0.01 cal. A new classic test checks every unit that one call of `ENERGY` and of `SPEED` gives. The two short
  READMEs of its projects are gone.
