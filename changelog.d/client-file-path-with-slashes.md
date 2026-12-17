### Fixed

- On Windows, saving the ADS or OPC UA client's settings wrote the client file's path into
  `runtime.toml` with backslashes, such as `configs\client.toml`, so that the project named another
  file on Linux and macOS. The path is now written with `/` on every system (specification 11,
  "Communication apply mutation and security").
