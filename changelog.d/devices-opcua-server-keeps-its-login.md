### Fixed

- Devices & Connections: saving the OPC UA server's form keeps the user name and password that
  `runtime.toml` stores for the server. The form never shows them, and a Save deleted them where
  anonymous access was on, or was refused until they were typed again where it was off. Fields left
  empty now keep the saved values, a new password alone changes only the password, and the new
  **Remove saved login** saves the server without its login. `trust-runtime comm apply` of the OPC
  UA server keeps the stored login the same way (specification 11, communication apply mutation).
