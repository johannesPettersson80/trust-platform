### Fixed

- The OPC UA servers of the 27 OSCAT example projects that run one published nothing: their `expose` lists
  named object properties, which are not variables. Each `Main` now keeps copies of those values under the
  listed names, and a test checks every pattern.
