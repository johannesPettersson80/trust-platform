### Fixed

- A derived class's variable named like a `PRIVATE` variable of its base, which IEC 61131-3 allows, is now a
  variable of its own in a compiled program, and a property read by name from an HMI page or `ctl` reads the
  right one. Both classes saw one value.
