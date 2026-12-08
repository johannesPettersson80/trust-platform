### Security

- The "truST Debug" output channel no longer shows control tokens: an attach request was logged in full with
  its `authToken`. The channel now logs each session's name, type and request, and each Debug Adapter Protocol
  message's kind, command, sequence, result and error, never its arguments or body.
