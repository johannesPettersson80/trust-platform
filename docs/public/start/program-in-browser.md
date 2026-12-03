# Program In Browser IDE

## Truth First

- Browser IDE lives at `/ide`
- Browser IDE is served by `trust-runtime ide serve`
- default runtime web binding is often loopback-only
- if the URL must be reachable from another host, expose it safely:
  [Networking And Remote Access](../connect/networking-and-remote-access.md)

## For Administrators

Start the standalone Browser IDE:

```bash
trust-runtime ide serve --project examples/tutorials/12_hmi_pid_process_dashboard
```

Or from the repo root:

```bash
cargo run -p trust-runtime --bin trust-runtime -- ide serve \
  --project examples/tutorials/12_hmi_pid_process_dashboard
```

This gives you:

- Browser IDE on `http://127.0.0.1:18080/ide`

## For Browser Users

Open:

- `http://127.0.0.1:18080/ide`

Then:

1. open `src/main.st`
2. run build
3. run validate
4. inspect the project tree

## What Success Looks Like

- `/ide` loads the project and lets you browse files
- build and validate complete without errors

![Browser IDE](../assets/images/browser/ide-tutorial-loaded.png)

*Figure:* The browser IDE with the shipped tutorial project already loaded.
Open the project tree from here, then open `src/main.st` before you build or
validate.

## See Whether The Runtime Runs Your Project

When the IDE is connected to a runtime, the badge in the header and in the
status bar compares your project with the program that the runtime runs:

- **In sync**: the program was built from the project's sources, as they stand
  in the editor, unsaved edits included.
- **Modified**: the program was built from other sources. Click the badge to
  see the files that differ, each with its change (modified, added or removed),
  and click a file to open it.
- **Not deployed**: the runtime holds no program.
- **Unknown**: the runtime did not report the sources of its program, as a
  runtime of an older version does not.

A program built for a computer holds the text of each of its files, so the IDE
can name each file that differs. A program built for a chip holds none by
default: the IDE still tells whether the sources differ, but it can name only
the files that were added or removed. Set `embed_source = true` under `[build]`
in [`trust-lsp.toml`](../reference/config/trust-lsp-toml.md) to name them all.

## If It Fails

- URL works on the host but not another machine: check loopback-only binding and
  [Networking And Remote Access](../connect/networking-and-remote-access.md)
- `/ide` loads but you cannot edit: confirm the runtime/session mode

## Next

- [Runtime UI And Control](../operate/runtime-ui-and-control.md)
- [Network And Remote Access](../connect/networking-and-remote-access.md)
