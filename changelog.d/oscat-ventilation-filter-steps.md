### Changed

- The OSCAT example `ventilation_filter` walks through both of its projects step by step, with the output of real
  test runs. Its tests checked the filters' first calls only; a new test in each project puts a step through both
  filters in simulated time and finds 65.1 % of it after one time constant, 1 - 0.9^10, and the exhaust filter's gain
  of 2. The OOP program sets its filters up once. The two short READMEs of its projects are gone.
