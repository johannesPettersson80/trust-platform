### Security

- Every request of the Web IDE, and the standalone IDE's save of an I/O configuration, reads at most
  1 MiB of its body, as the runtime's other routes do: a larger body is refused with HTTP 413 and
  `contract_violation`, and a body that is not the route's JSON with HTTP 400 and
  `contract_violation`. The session, project, file, analysis, telemetry and `runtime.toml` key
  routes read a body of any size before, so that a client allowed to send them could make the
  runtime hold as much memory as it sent.
