### Security

- Deployment, rollback, pairing, the I/O configuration and the I/O connection tests of the runtime's
  web API apply the POST admission rules of the other routes that change the runtime (specification
  11 §6.9.7). They read their bodies without them, and the default `local` authentication admits
  every request from the runtime's own computer as Admin, a page that its browser shows included.
  So a web page of another site could deploy or roll back a program, start or claim a pairing, or
  rewrite the I/O configuration of a runtime on the computer that showed it. These routes now
  refuse a request with another site's `Origin` with HTTP status 403, and a body that is not JSON,
  where they take JSON, with 415.
- A program on another computer that calls these routes, such as a pairing claim, sends the
  runtime's own address as its `Origin` (`https://<host>:<port>`), as tutorial 16 now shows.
  Without it the request is refused with 403, as the other routes that change the runtime refuse
  it.
