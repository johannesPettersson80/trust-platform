### Added

- `config.get` (`trust-runtime ctl config-get`) reports `web.url`, the URL at which the runtime serves
  its web interface, from the moment its listener is bound: with a configured port 0, the port the
  operating system chose, and `https` for a listener with TLS. It is null while no listener is bound
  (specification 11, `config.get`).

### Fixed

- The terminal console (`trust-runtime ui`) shows the address at which the runtime serves its web
  interface, in its status panel and in `/status`. It showed the configured `web.listen` behind
  `http://`, which named port 0 for a runtime given another port, `http` for a listener with TLS, and
  an address for a runtime whose web interface was off. It now shows `disabled` for one that serves
  none, and the configured address followed by `(configured)` while no listener serves it.
- The `Open:` line of the start-up banner names an IPv6 address in brackets, as the web server
  does. For `[::1]:8080` it printed `http://[:8080`.
