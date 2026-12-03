### Security

- The HMI's live value stream (`/ws/hmi`) refuses a connection from another site's page with HTTP
  status 403 (specification 39 §21.5). Browsers let any page open a WebSocket to any address, and
  the stream checked no `Origin`, so a page of another site could read the live values, alarms and
  events of an HMI page from a runtime that the browser could reach and authenticate to, such as one
  on the user's own computer in the default `local` authentication. The runtime's own pages, and
  programs, which send no `Origin`, connect as before.
