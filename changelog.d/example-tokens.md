### Security

- The examples commit no token. Ten of them, `conveyor` among them, held
  `[runtime.mesh] auth_token = "trust-example-token"`, which every truST user can read, so a project
  made from one whose mesh you turned on accepted every runtime that knew it. If your project came
  from an example, remove that line from its `runtime.toml`, or set a long random token of your own,
  the same on every runtime of the mesh. The plant library's examples no longer name a TCP control
  endpoint with a token but use the platform's default endpoint, and the Runtime Cloud profiles
  say in a comment where your own mesh token goes instead of holding a placeholder (specification
  11).
