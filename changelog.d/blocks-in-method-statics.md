### Fixed

- A communication block that a method of a function block keeps in `VAR_STAT` (or `VAR_INST` under a CODESYS
  profile) now communicates. A `TcpClient`, `TcpServer`, `UdpSocket`, `EnipMessage`, S7 or `Link` block there
  exchanged nothing and reported no error, and an alarm there never reached the alarm list. A block in a
  function's or a program's own method was served already.
- A recording keeps the bytes that a block receives into a buffer in a method's `VAR_STAT`, and a replay
  writes them back.
