### Security

- In the web server's default `local` authentication, a client on the runtime's own computer is
  Admin only when it opens the runtime as `localhost` or by a loopback address such as `127.0.0.1`
  (specification 11 §6.9.7). The runtime made every connection from its own computer Admin,
  whatever name the client used. A web page of another site could re-resolve its own name to the
  address `127.0.0.1` (DNS rebinding): the browser then connected from the computer itself and sent
  the page's name, so the page could read and change the runtime, its program and its project, as
  the runtime's own pages can. A client that names the runtime otherwise, such as by the computer's
  host name, is now refused with HTTP status 401; use `http://localhost:<port>` or
  `http://127.0.0.1:<port>`, or `token` authentication, which a runtime behind a reverse proxy on
  its own computer needs.
