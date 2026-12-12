### Fixed

- Adding an OPC UA server's nodes from the Devices & Connections browse pane keeps the OPC UA
  client's other connections. The Add wrote `opcua_client.toml` with only the new connection, so
  every saved connection, its points and its login were gone. Nodes added for a server that the
  client already reads under the same name now go into that connection after its last point, and
  its settings and login stay. A node bound to a variable that the client already binds to another
  node, or a connection whose name the client uses for another server, is refused and changes
  nothing.
