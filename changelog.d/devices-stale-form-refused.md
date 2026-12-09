### Fixed

- Devices & Connections no longer changes another connection from a form that is out of date.
  After another window, a text editor or the Web IDE removed a connection from `io.toml`, a form
  still open on it acted on the connection that took its place: a second **Remove** removed the
  next connection of the protocol, and **Save** wrote the form over it. Each action of a
  connection's form, in the canvas and in the panel, now names the connection's settings as the
  form showed them from the place that it writes, the project's files or the running runtime,
  and the runtime refuses the action and writes nothing when that connection has changed: "This
  connection changed since it was shown; open it again." After its own **Apply to running
  runtime**, **Enable** or **Disable**, the panel's form shows the connection as it was stored,
  so that its next action acts on it (specification 11, communication apply mutation;
  specification 25 §5.9).
