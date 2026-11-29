### Fixed

- The OPC UA servers of the 27 OSCAT example projects that run one published nothing that their `expose` lists name:
  the lists named properties of the objects in each project's `Main`, which are not variables, and the boiler room's
  named another instance. Each `Main` now keeps copies of those values, taken at the end of each scan, under the names
  the lists give; the lists of seven examples name what their objects offer, such as the tunnel washer's decision and
  its outputs. A test checks that each pattern of every example's OPC UA list matches a published variable.
