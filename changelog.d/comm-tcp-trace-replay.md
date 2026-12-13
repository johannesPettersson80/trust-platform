### Added

- A cycle trace keeps what the runtime wrote into the program's `Comm.TcpClient` blocks: the bytes
  each received, by the variable its `RxBuffer` names, and each output whose value changed
  (specification 49 §11). `trust-dev replay` writes them back in the same cycles, so a program
  that talks TCP replays on the engineering computer without a network.
