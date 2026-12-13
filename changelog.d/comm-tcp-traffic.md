### Added

- Each `Comm.TcpClient` and `Comm.TcpServer` keeps its latest traffic (specification 49 §8 item 3):
  the bytes each way, in the pieces the runtime read and wrote, each with its time in UTC, its
  direction and its cycle, and the connection's events in their place among them: each opening and
  end of a connection, even while the event store counts them, so that each connection's bytes lie
  between its own, and the failed attempts as the event store records them. A computer
  keeps the newest 64 KiB and 4,096 pieces of each block, and the traffic stays after the program
  stops, so that the bytes of a fault can still be read. `comm.traffic` (Engineer) answers it part
  by part and follows it with `after`; `trust-runtime ctl traffic <link>` prints it, a piece per
  line.
