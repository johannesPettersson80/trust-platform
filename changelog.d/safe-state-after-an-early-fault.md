### Fixed

- A fault leaves every output that the safe state does not name at its last value, wherever in the
  cycle it happens. Before, an output write that had been queued for a cycle (`io.write`, Live Values)
  reached its output with the safe state when that cycle failed before the program ran, such as at a
  link, and a fault in the first cycle after an online change switched every such output off.
- A restart leaves an output that no variable of the program is located at as its device holds it.
  Before, such an output that a tool had switched on (`io.write`) came on by itself with the first
  cycle after the restart, although the safe state had switched it off.
