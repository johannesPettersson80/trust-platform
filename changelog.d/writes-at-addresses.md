### Fixed

- A value that a tool writes at a `%M` address is the value of the variable at that address at once. The variable
  took it only with the next cycle: a restart or an online change before that lost it, and it could replace a
  value that a protocol had just written.
- A tool's write at a hierarchical output address, such as `%QX1.2.4`, keeps its effect. The next cycle replaced it
  with the variable's value.
- A tool's write at a hierarchical address, such as `%MW1.2.3`, reaches every variable at that address. It reached
  the first one only.
- `io.list`, `io.read` and Live Values show a hierarchical address with its own value and its own force mark. They
  showed the value at the address `%QX1.4` for `%QX1.2.4`.
- A write or a force at an address while the program stands at a breakpoint reaches the statements that follow. They
  read the value from before, and a write at an input was lost.
- At a breakpoint, writing or forcing a variable by name also updates its input or marker address, including
  the bytes of an overlay member. The input image could disagree with the value the program read.
- At a breakpoint, an address write that the input or marker sample would refuse is reported and leaves the
  value unchanged. The scan can resume.
- The reads after a stop or a fault show the inputs and the memory of the last scan that completed. After a failed
  cycle they showed those of that cycle under the number of the scan before it.
- A force that is released while a cycle runs is marked in that cycle's values to the end.
