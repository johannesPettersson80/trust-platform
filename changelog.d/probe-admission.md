### Security

- The web IDE's runtime probe (`POST /api/probe`) applies the POST admission rules of the routes
  that change the runtime, and probes only a runtime's web origin, `http://` or `https://` with a
  host and an optional port (specification 11, runtime discovery). It applied neither rule, and the
  default `local` authentication admits every request from the runtime's own computer as Admin, a
  page that its browser shows included. So a web page of another site could make the runtime send
  its probe to one of its own routes, such as `http://127.0.0.1:8080/api/setup/apply#`, and apply
  setup with its defaults, start a pairing or roll back a stopped runtime. The probe
  now refuses another site's page with HTTP status 403, a body that is not JSON with 415, and a URL
  with a path, a query, a fragment or user-info with 400, and then sends nothing.
- A program on another computer that calls the probe sends the runtime's own address as its
  `Origin`, `http://<host>:<port>`, or `https://` when the runtime uses TLS, as on the other routes
  that change the runtime. Without it the probe is refused with 403.
