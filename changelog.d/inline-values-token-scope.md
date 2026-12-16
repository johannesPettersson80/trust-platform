### Security

- Inline values while debugging no longer send `trust-lsp.toml`'s `[runtime] control_auth_token` to the endpoint of
  the editor's `trust-lsp.runtime.controlEndpoint` setting when the file names no `control_endpoint`. A token goes
  only to the endpoint written next to it: the editor's endpoint is contacted with the editor's own token or none.
