### Fixed

- The Agent API's `runtime.validate` (`trust-dev agent`) made its own, partial copy of the checks of
  `trust-runtime validate`. It refused a project for the parameters of a disabled I/O driver, which the start leaves
  alone, and accepted projects that the start refuses: a `runtime.toml` that names a resource the program does not
  declare, an identify output the program writes, and composed drivers' tag mappings the start rejects. It now makes the
  same checks through the same library function and answers the same report as `trust-runtime validate --ci`, the
  start's warnings under `warnings` included, and its `io_drivers` lists the enabled drivers only.
