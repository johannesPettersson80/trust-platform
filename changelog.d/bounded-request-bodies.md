### Security

- The web API's deployment, rollback, setup and I/O configuration and test routes read a request body up to a
  limit, as the other routes do: 256 MiB for a deployment and 1 MiB for the others, refusing a larger body
  with 413. An admitted client could make the runtime hold any amount of memory.

### Fixed

- A web API rollback whose body is not JSON is refused with 400 instead of rolling the program back. An empty
  body is still a rollback without a restart.
