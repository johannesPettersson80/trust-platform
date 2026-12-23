### Fixed

- An online change that removes the program's last input or output no longer faults the program. GPIO,
  EtherCAT and a board's lines failed at the next scan, since their addresses lay past the shorter process
  image. An output that the changed program no longer has keeps its level; a stop or a fault no longer
  switches it off unless `[[io.safe_state]]` names it.
