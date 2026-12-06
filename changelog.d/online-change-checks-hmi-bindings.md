### Changed

- An online change (`bytecode.reload`, which the terminal console's `/reload` and the agent's
  `runtime.reload` and `runtime.compile_reload` send) is checked against the bindings of the HMI
  that the runtime serves, as an installation is. A program that would break bindings is refused
  with `hmi_bindings_broken`, which names each binding by file, line and message, unless the request
  has `accept_broken_bindings: true`; the reply of the applied change and its audit record then list
  the bindings it broke. Before, the change ran and the HMI showed those bindings as "not in running
  program" from then on.
