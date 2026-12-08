### Added

- `trust-runtime ctl config-get` reports `web.url`, the URL at which the runtime serves its web interface once
  its listener is bound: the chosen port for port 0, and `https` with TLS. It is null while no listener is
  bound.

### Fixed

- The terminal console (`trust-runtime ui`) shows the address at which the web interface is served, `disabled`
  when it is off, and the configured address with `(configured)` while nothing listens. It showed the
  configured `web.listen` behind `http://`.
- The start-up banner's `Open:` line puts an IPv6 address in brackets (`http://[::1]:8080`).
