### Security

- The HMI's live value stream (`/ws/hmi`) refuses a connection from another site's page with 403. It checked
  no `Origin`, so another site's page could read an HMI's live values, alarms and events from a runtime that
  the browser reaches, such as one on the user's computer in the default `local` authentication.
