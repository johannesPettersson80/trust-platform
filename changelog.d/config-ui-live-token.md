### Security

- The standalone IDE (`trust-runtime ide serve`) sends its live connection's token only to the runtime that it
  was given for. `GET /api/config-ui/live/state` connected to any runtime that its `target` named and sent it
  the token, and any web page can send such a GET. It now reads the connected runtime only and refuses another
  `target` with 400; a connection to another runtime no longer sends the previous runtime's token.
