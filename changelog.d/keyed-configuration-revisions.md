### Security

- The revision that the web interface gives a configuration file (`runtime.toml`, `io.toml`, a source of the
  standalone IDE) is an HMAC-SHA-256 under a key that the runtime draws at random when its web server starts and
  keeps in memory. It was the plain SHA-256 of the text, which `GET /api/ide/io/config` and
  `GET /api/config-ui/io/config` give beside the text with its secrets redacted, so a client could test guesses of a
  redacted password, such as an MQTT broker's, offline. A revision read before the runtime started again is now
  stale, and a save that names it is refused as a conflict that names the current revision.
