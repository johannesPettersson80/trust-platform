### Added

- `Comm.TcpClient` shows a dead connection within 45 seconds (specification 49 §8 item 6). Its new
  input `KeepAlive`, `T#30s` by default, sets how long a connection may carry nothing before the
  runtime probes the peer. When the peer answers nothing for `KeepAlive` plus 15 s, the block loses
  the connection with `PeerSilent`, and `LastError` says how long the peer was silent. Without it,
  an operating system notices an idle dead connection after two hours, or never.
