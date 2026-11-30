### Fixed

- Devices & Connections: an OPC UA server without patterns publishes every variable, but its summary read `None`; it
  now reads `Every variable, at most 128 nodes`, with the server's `Max nodes`. Its patterns, which match globals and
  program variables such as `Main.Speed`, are `Published variables` in its form and its summary instead of
  `Exposed globals`, and the summary counts them as patterns.
