### Security

- The standalone IDE (`trust-runtime ide serve`) sends the token of its live connection only to the
  runtime that it was given for (specification 11). Its state route,
  `GET /api/config-ui/live/state`, connected to whatever runtime its `target` query named and sent
  it the token, and any web page can send such a GET, with an image, to an IDE on the computer that
  shows it. A connection to another runtime without a token also sent it the previous runtime's
  token. The state route now reads the connected runtime only and refuses another `target` with
  HTTP status 400, and a connection to another runtime sends only a token given for it.
