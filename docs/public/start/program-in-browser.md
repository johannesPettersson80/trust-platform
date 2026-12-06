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

The first time you open a project, the editor shows the welcome panel. After
that, the IDE shows the files you had open in that project in this browser
again, with the one you worked in at the front. It never opens a file by
itself, so the report that a build writes to `build/` opens only when you open
it.

If the IDE cannot start, the editor area says why in place of the welcome
panel, in the runtime's words. For example, a runtime with `local`
authentication admits only a browser that opens it as `localhost` or
`127.0.0.1`, and the message says what to change. Change it, then click
**Try again**.

The status bar keeps to one row. When the project's path is too long for it,
the path is cut in the middle, so that its start and the project's folder
stay in view; hover over it to see the whole path.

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

## Deploy Your Project

Connect the IDE to a runtime, then click **Deploy** beside **Build** in the
header. The IDE asks you to confirm and saves your open files. Then it:

1. builds the project for the runtime's CPU (x86-64 or 64-bit Arm);
2. stops the runtime's program;
3. installs the new program on the runtime and starts it cold: its `RETAIN`
   variables take their initial values.

The task panel shows each step with the build's output. When the build fails,
the runtime keeps running its program. When the runtime refuses the new
program, for example because it takes only signed deployments, the IDE starts
the program that ran before again with a warm restart, which keeps its
`RETAIN` values, and the task panel says why. Deploying needs administrator
access to the runtime; a runtime on another computer gets the user name and
password that you connected with.

The IDE sends the program alone, as `trust-runtime ctl install` does. The
runtime keeps the files of its own project folder, and the program carries the
text of each of its files, which the badge above compares. The runtime's HMI is
not checked against the new program: a binding to a variable that the new
program lacks shows as "not in running program". The standalone IDE
(`trust-runtime ide serve`) runs no program of its own, so connect it to a
runtime before you deploy.

## If It Fails

- URL works on the host but not another machine: check loopback-only binding and
  [Networking And Remote Access](../connect/networking-and-remote-access.md)
- `/ide` loads but you cannot edit: confirm the runtime/session mode

## Next

- [Runtime UI And Control](../operate/runtime-ui-and-control.md)
- [Network And Remote Access](../connect/networking-and-remote-access.md)
