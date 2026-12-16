### Fixed

- A deployment through the web interface, and its check, read the installed `runtime.toml` and `io.toml` as the Web IDE
  reads a project file. One that is a symbolic link, a named pipe or larger than 262,144 bytes refuses the deployment,
  and the refusal names it. Before, the deployment read such a file whole, followed a link, which could take its
  signature policy from a file outside the project, and treated a named pipe as no file.
