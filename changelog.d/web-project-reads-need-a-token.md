### Security

- With `[runtime.web] auth = "token"`, `GET /api/program`, `GET /api/source` and `GET /api/setup/defaults`
  require the Viewer role; any client that reached the web port could read the Structured Text sources and the
  setup's defaults.
