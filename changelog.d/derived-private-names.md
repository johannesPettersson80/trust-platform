### Fixed

- In a compiled program, a derived class's variable named like a `PRIVATE` variable of its base, which
  IEC 61131-3 allows, is now a variable of its own. Before, the derived class's methods and its
  clients read and wrote the base's variable instead, so both classes saw one value.
- A property that an HMI page or `ctl` reads by name reads the variable that its GET returns where a
  derived class declares a variable named like its base's `PRIVATE` one. Before, the derived class's
  own property read the base's variable.
