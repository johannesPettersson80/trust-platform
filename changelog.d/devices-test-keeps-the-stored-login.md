### Fixed

- Devices & Connections: **Test** of a saved MQTT connection whose form shows its stored password as
  `<redacted>` works at a runtime on another computer. The Test sent the text `<redacted>`, which
  such a runtime refused as a secret on its channel. The Test now names the connection, and the
  runtime keeps the stored password in the marker's place, as Apply does, so nothing secret travels.
  As with Apply, a Test whose broker, TLS settings, user name or client ID changed asks for the
  password again, and a password typed into the form is still never sent over plain TCP to another
  computer (specification 11, communication apply mutation and security).
- Devices & Connections: **Test** of an OPC UA client connection that signs in with a stored user
  name and password signs in with them, as the runtime does, instead of asking for the password:
  the runtime takes the login that its client file stores for the connection with the same name and
  endpoint, while the connection keeps the stored security.
