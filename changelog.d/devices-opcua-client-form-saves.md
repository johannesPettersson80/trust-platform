### Fixed

- Devices & Connections: a Save of the OPC UA client's form was refused for the `username_set` that the
  form shows of each connection. A Save now writes the connections as the form shows them and keeps
  each connection's saved user name and password, which the form never shows, while the connection
  keeps its name and server.
