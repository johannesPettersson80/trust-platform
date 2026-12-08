### Changed

- An online change (`bytecode.reload`, as the console's `/reload` and the agent's reloads send it) is checked
  against the served HMI's bindings: a program that breaks bindings is refused with `hmi_bindings_broken`
  unless the request has `accept_broken_bindings: true`, whose reply and audit record list them.
