### Added

- The SysSocket layer lets CODESYS socket code run unchanged under the CODESYS profile
  (specification 49 §14, `libraries/syssocket`). A project adds the `SysSocket` library, and its
  program calls `SysSockCreate`, `SysSockConnect`, `SysSockSend`, `SysSockRecv`, `SysSockSendTo`,
  `SysSockRecvFrom`, `SysSockBind`, `SysSockListen`, `SysSockAccept`, `SysSockSelect` and the other
  calls with CODESYS's types, constants and result codes. Each socket the program creates is one of
  `Comm.TcpClient`, `Comm.TcpServer` and `Comm.UdpSocket`, so `[runtime.sockets]` lists what it may
  reach, a failure has the block's cause and text, and its link keeps the events and the traffic and
  is diagnosed with `ctl diagnose`. `SysSockSendTo` sends through the socket's `UdpSocket`, so the
  runtime decides its destination with the one rule of a block's send. Sockets are non-blocking
  only: a call that would wait on a blocking socket does nothing on the network and answers
  `ERR_NOT_SUPPORTED`, with the reason in `SysSocket.Info[n].LastError`.
- The runtime writes two outputs into the blocks of the layer, `SockResult`, the CODESYS result code
  of the block's state and latest error, and `SockWrites`, how often the runtime has written the
  block. The mapping is in the portable core (`trust-runtime-core`, `sockets::codesys`).
- The Comm library guide has a chapter on the layer, and the example project
  `examples/communication/syssocket` runs a CODESYS weighing station against a simulated scale.

### Fixed

- Two forms that CODESYS code uses now build under the CODESYS profile, where the build refused them
  with "not compiled yet": a pointer compared with another pointer (`hSocket = RTS_INVALID_HANDLE`
  compares the addresses, as it does under the IEC rules), and an integer stored as a bit string of
  its width or the other way (`sin_port := SysSockHtons(8080)` stores a `WORD` in a `UINT`, keeping
  its bits). A store between an integer and a bit string of different widths, and the address of a
  member of a `STRUCT OVERLAP`, still stop the build.
