### Fixed

- On Windows, a Modbus TCP connection, a device link's `tcp://` bridge and the HMI agent's
  connection to a simulator no longer read their connection again after a read that ran out of
  time. Windows leaves such a connection in an indeterminate state, so the read could fail with
  `Overlapped I/O operation is in progress` and drop the connection, or lose a response. These
  connections are now read without blocking and looked at every millisecond while they wait.
