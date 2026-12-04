### Fixed

- In a compiled program, a derived class's variable named like a `PRIVATE` variable of its base, which
  IEC 61131-3 allows, is now a variable of its own. Before, the derived class's methods and its
  clients read and wrote the base's variable instead, so both classes saw one value.
