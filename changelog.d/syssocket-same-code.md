### Added

- `SysSocket`, the library for CODESYS socket code, takes its names with their namespace too, as
  CODESYS programs write them: `SysSocket.SysSockSend`, `SysTypes.RTS_IEC_HANDLE`,
  `CmpErrors.Errors.ERR_OK`. Before, only the names alone were declared.
- `SysSockGetHostByName` and `SOCK_HOSTENT`: a program reaches a host by its name. The call never
  waits for a name server. It answers with an address that stands for the name, and the runtime
  resolves the name when the program connects or sends to it, under the entries of
  `[runtime.sockets]` for the name or its address.

### Changed

- A `SysSocket` program may send several times in a scan and in every scan, up to 4,096 bytes a scan,
  as a CODESYS program does. Before, a send answered 0 bytes while the one before was on its way,
  which many programs take for a failure and close the connection.
- What a program sent before `SysSockClose` still goes to the network, for at most 5 s. Before, a
  close in the scan of the last send lost it.

### Fixed

- `SysSockAccept` gives a program a listener's clients in the order in which they connected. Two that
  connected at nearly the same moment could come in the opposite order. A listener that the
  `SysSocket` library made after a refused one could also answer a client that never was.
- A TCP block's `Received` bytes never show before `Connected`. In rare scans they came one scan
  early.
- A `Comm.TcpServer` whose client leaves shows it, with the cause in `ErrorID`, also when the next
  client connects before the next scan. Before, `Connected` stayed TRUE, and a send that the program
  asked for the first client could go to the second. A `Comm.TcpClient` that connects again within
  one scan shows the lost connection in the same way.
- A connection that `SysSockConnect` made and that ended before the next scan gives the program every
  byte that it brought. Before, the call answered a failure, and bytes could be lost.
- A program that sends in every scan and never reads its `SysSocket` socket goes on sending when its
  peer sends more than the library holds. Before, it stopped.
- The README and the extension's page said that all CODESYS socket code runs unchanged. It does with
  non-blocking sockets; the manual lists the limits.
- A UDP socket, a `Comm.UdpSocket` too, that sends to one host by its name and then to another never
  sends to the first one's address. When the name server's answer for the first name came late, the
  second datagram took it and went to the wrong host.
