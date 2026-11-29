### Fixed

- The OPC UA server's form in Devices & Connections proposed `expose = ["global.*"]`, which matches no OPC UA name, so a
  server saved with it published nothing. It now proposes no pattern, with which the server publishes every variable,
  at most Max nodes, and its help names the patterns that match: a global's name, such as `TankLevel`, and a program
  variable's, such as `Main.Speed`. The ADS server's form keeps `global.*`, which its symbol names start with.
