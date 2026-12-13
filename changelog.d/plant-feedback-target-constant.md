### Fixed

- A simulated plant no longer writes its feedback into a `CONSTANT` variable of the program: a
  symbolic feedback target that names a constant now faults the plant at its first publish, naming
  the target, as every other write refuses a constant (specification 46 §13.2; IEC 61131-3
  §6.5.2.1).
