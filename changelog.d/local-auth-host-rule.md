### Security

- In the default `local` authentication, a client on the runtime's own computer is Admin only when it opens
  the runtime as `localhost` or a loopback address. Every local connection was Admin, so another site's page
  could re-resolve its name to `127.0.0.1` (DNS rebinding) and read and change the runtime, its program and
  its project. A client that names the runtime otherwise is refused with 401: use `http://localhost:<port>`,
  or `token` authentication behind a reverse proxy.
