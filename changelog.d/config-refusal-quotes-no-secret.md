### Security

- A refusal of `runtime.toml`, `io.toml`, `simulation.toml`, `ads.toml` or `opcua_client.toml` that TOML's reading
  makes no longer quotes the line of the file it refuses, and a refusal of a secret's value (`password`,
  `auth_token`, `token` and the other secret keys) names the key and not the value. Before, a stored malformed
  password or token appeared in the error that the runtime, `trust-runtime check`, the editor and Devices &
  Connections showed. The refusal still names the file, the line and the column:
  `runtime.toml: TOML parse error at line 10, column 14: the value of `auth_token` is not valid: expected a string`.
