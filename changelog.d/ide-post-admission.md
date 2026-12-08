### Security

- Every POST of the Web IDE (`/api/ide/...`) applies the POST admission rules before its session check:
  another site's page is refused with 403 and a body that is not JSON with 415. In the default `local`
  authentication any web page could open Web IDE sessions and push the IDE's own session out. The IDE's page
  and a program on the same computer work as before; a program on another computer sends the IDE's address as
  its `Origin`.
