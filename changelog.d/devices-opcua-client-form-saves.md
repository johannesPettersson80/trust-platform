### Fixed

- Devices & Connections: a Save of the OPC UA client's form was refused for the `username_set` that the
  form shows of each connection. A Save now writes the connections as the form shows them and keeps
  each connection's saved user name and password, which the form never shows, while the connection
  keeps its name and server. A connection whose security changes needs its password typed again, so
  that a saved password never goes over weaker security than it was saved for.
