### Security

- Every POST of the Web IDE (`/api/ide/...`) applies the POST admission rules before its session
  check, as the runtime's other routes do (specification 11): another site's page is refused with
  HTTP status 403, and a body that is not JSON with 415. Only the deployment applied them, so in
  `local` authentication, the default, any web page could open Web IDE sessions on the computer
  that showed it and push the IDE's own open session out. The IDE's own page and a program on the
  same computer, which may omit `Origin`, work as before; a program on another computer sends the
  IDE's address as its `Origin`.
