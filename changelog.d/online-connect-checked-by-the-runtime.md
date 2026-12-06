### Changed

- The browser IDE's runtime decides what an address typed in the connection dialog names. `POST /api/probe` takes the
  address and the port as typed (`url` and `port`), answers the runtime's origin and whether it is the IDE's own
  runtime (`origin`, `this_runtime`), and refuses an address with a path, a query or user-info with a hint of the
  forms it takes, which the dialog shows. It also takes an address without `http://`, such as `192.168.1.20:8080`.

### Fixed

- The browser IDE of a runtime that serves HTTPS did not connect to that runtime: it took the address that it fills in,
  without a scheme, for another runtime and asked it over HTTP.
- The browser IDE's connection dialog ignored its port field for an IPv6 address in brackets, such as `[fe80::1]`.
- A runtime under **Recent** in the browser IDE's connection dialog that serves HTTPS was reconnected over HTTP,
  because the list kept its address without the scheme.
