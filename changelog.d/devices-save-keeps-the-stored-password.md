### Fixed

- Devices & Connections: saving an MQTT connection's form, or enabling it, keeps the password that
  `io.toml` stores. The form shows a stored password as `<redacted>`, and a Save wrote that text as
  the password, so the broker refused the runtime's login at its next start and the password was
  lost. `trust-runtime comm apply` now keeps the stored value of a secret sent as `<redacted>`, as
  the Web IDE's I/O configuration does, while the broker, TLS settings, user name and client ID stay
  the same; otherwise it asks for the password again and writes nothing (specification 11,
  communication apply mutation).
- `trust-runtime comm apply --action validate` of a selected connection that is not configured, or
  that changed since it was shown, answers with that refusal instead of `Configuration validated`.
