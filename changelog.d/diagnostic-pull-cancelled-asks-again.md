### Fixed

- In VS Code, a file's problems could vanish until its next change when the language server set a
  pull of them aside for a newer request. The server answered such a pull with `ContentModified`,
  which VS Code's language client takes for an empty list; it now answers with LSP's
  `ServerCancelled` and `retriggerRequest`, and VS Code pulls the problems again (specification 14
  §6.2.6).
