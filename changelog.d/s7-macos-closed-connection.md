### Fixed

- On macOS, truST now reports an S7 connection that the CPU closed or reset as closed or lost.
  EtherNet/IP reports a lost connection when the controller resets it. Both could previously
  report "Invalid argument".
