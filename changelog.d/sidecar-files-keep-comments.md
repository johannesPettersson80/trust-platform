### Fixed

- Devices & Connections' Apply of ADS and OPC UA client connections edits `ads.toml` and
  `opcua_client.toml` in place. The files keep their comments, blank lines and order: a connection
  keeps the comments above it and its points, a removed point takes only its own comment, and a
  new connection or point goes after the one before it. The Apply wrote the whole file again and
  dropped every comment.
- The ADS symbol import writes its connection in the place of the connection of its name, or after
  the last connection, and keeps the other connections, lines and comments of `ads.toml` as they
  are written. It wrote the whole file again, sorted by connection name and without its comments.
