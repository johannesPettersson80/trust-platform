### Security

- The Web IDE issues no session when the operating system's secure random source fails, and answers
  `POST /api/ide/session` with HTTP status 500 (specification 11). It used to ignore the failure and
  issue a token of 32 zero bytes, the same for every session, which anyone could then send.
