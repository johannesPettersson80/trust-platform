### Security

- The Web IDE issues no session, answering 500, when the system's secure random source fails; it issued a
  token of 32 zero bytes, the same for every session.
