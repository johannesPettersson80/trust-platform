### Security

- The standalone IDE (`trust-runtime ide serve`) applies the POST admission rules of the runtime's
  web API (specification 11 §6.9.7) to every route that changes a workspace. Its routes read their
  bodies without them, and its `local` authentication admits every request from its own computer
  as Admin, a page that the computer's browser shows included. So a web page of another site could
  rewrite a runtime's configuration, I/O configuration or program, create or delete a runtime,
  start or stop it, or change the live targets. These routes now refuse a request with another
  site's `Origin` with HTTP status 403, and a body that is not JSON with 415.
