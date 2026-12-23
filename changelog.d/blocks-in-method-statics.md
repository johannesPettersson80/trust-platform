### Fixed

- A communication block that a method of a function block keeps in `VAR_STAT` (or `VAR_INST` under a CODESYS
  profile) now communicates. A `TcpClient`, `TcpServer`, `UdpSocket`, `EnipMessage`, S7 or `Link` block there
  exchanged nothing and reported no error, and an alarm there never reached the alarm list. A block in a
  function's or a program's own method was served already.
- A recording keeps the bytes that a block receives into a buffer in a method's `VAR_STAT`, and a replay
  writes them back.
- A warm restart keeps a method's retained `VAR_STAT` values, including those converted by an online
  change. A static marked `noinit` keeps its value at both cold and warm restarts.
- Under a CODESYS profile, blocks in a method's or function's `VAR_STAT` now start, leave and
  reinitialize with their instances. Their `FB_init` arguments, initial values and `no-exit` marks
  take effect as they do for other blocks.
