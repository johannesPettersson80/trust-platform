### Fixed

- An online change that removes the program's last input or output no longer faults the program. GPIO,
  EtherCAT and a board's lines failed at the next scan, since their addresses lay past the shorter process
  image. An output that the changed program no longer has keeps its level; a stop or a fault no longer
  switches it off unless `[[io.safe_state]]` names it.
- An online change keeps the value of a method's `VAR_STAT` whose type it changes, converted as every other
  variable's. It started anew.
- An online change is refused if a `TIME` carried to a `%M` address falls outside the range of unsigned
  whole milliseconds. The first scan could replace the value with zero. The running program then goes on as it
  was before the change, without what its `FB_exit` calls wrote.
