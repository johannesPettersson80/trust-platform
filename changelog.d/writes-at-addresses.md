### Fixed

- A value that a tool writes at a `%M` address is the value of the variable at that address at once. The variable
  took it only with the next cycle: a restart or an online change before that lost it, and it could replace a
  value that a protocol had just written.
- A tool's write at a hierarchical output address, such as `%QX1.2.4`, keeps its effect. The next cycle replaced it
  with the variable's value.
