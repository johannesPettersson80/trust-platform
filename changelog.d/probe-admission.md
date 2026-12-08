### Security

- The web IDE's runtime probe (`POST /api/probe`) applies the POST admission rules and probes only a runtime's
  web origin: another site's page is refused with 403, a body that is not JSON with 415, and a URL with a
  path, query, fragment or user-info with 400, and nothing is sent. Another site's page could make the runtime
  probe one of its own routes and apply setup, start a pairing or roll back.
- A program on another computer that calls the probe sends the runtime's own address as its `Origin`
  (`http://<host>:<port>`, or `https://` with TLS), or is refused with 403.
