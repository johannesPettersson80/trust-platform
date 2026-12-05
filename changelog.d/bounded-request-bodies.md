### Security

- The deployment, the rollback, setup and the I/O configuration and connection tests of the
  runtime's web API read their request bodies up to a limit, as the other routes do: 256 MiB for a
  deployment, which carries the program image, its sources and an HMI bundle, and 1 MiB for the
  others. They read a body of any size, so a client the runtime admitted could make it hold any
  amount of memory. A larger body is refused with HTTP status 413 (specification 11 §6.9.7).

### Fixed

- A rollback through the web API whose body is not JSON is refused with HTTP status 400. It was
  taken as a rollback without a restart and rolled the program back. An empty body is still the
  rollback without a restart.
