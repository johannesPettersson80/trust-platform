### Fixed

- A device that opens a connection for each telegram, sends it and closes loses none on a `Comm.TcpServer`,
  however soon it connects again: the next connection waits until the program has the last bytes of the one
  before. Those bytes were dropped without a word when the device was back before the next scan, and a device
  that was back at once could be turned away. A `Comm.TcpClient` connects again only once it has them too.
- The link of such a block says when bytes wait for the program: `120 B of the last connection wait for the
  program`.
