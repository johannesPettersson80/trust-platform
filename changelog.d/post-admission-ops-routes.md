### Security

- The runtime web API's deployment, rollback, pairing, I/O configuration and I/O test routes, and every route
  of the standalone IDE (`trust-runtime ide serve`) that changes a workspace, apply the POST admission rules:
  another site's `Origin` is refused with 403 and a body that is not JSON with 415. In the default `local`
  authentication another site's page could deploy or roll back a program, claim a pairing, or rewrite a
  runtime's configuration on the computer that showed it.
- A program on another computer that calls these routes sends the runtime's own address as its `Origin`
  (`https://<host>:<port>`), as tutorial 16 shows, or is refused with 403.
