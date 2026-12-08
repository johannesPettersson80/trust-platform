# truST PLC Operator Guide

Daily shop-floor commands without developer jargon.

## First-Time Setup

Start the PLC (zero‑config):
```
trust-runtime
```

Then open the Web UI and run the Setup wizard.  
Use `trust-runtime setup` only for system‑wide I/O setup or headless devices.

## Start / Stop

Start the PLC:
```
trust-runtime --project <project-folder>
```

From an empty folder:
```
trust-runtime
```

Stop the PLC:
```
trust-runtime ctl --project <project-folder> shutdown
```

## Check Status

```
trust-runtime ctl --project <project-folder> status
```

You should see one line such as:

```
state=running fault=none rt_profile=disabled rt_active=false
```

For cycle timing per task:
```
trust-runtime ctl --project <project-folder> stats
```

Or use the hybrid console:
```
trust-runtime play --project <project-folder>
```
Then type `/status` at the prompt.

## Monitor I/O

```
trust-runtime ctl --project <project-folder> io-read
```

Use the browser UI (if enabled):
```
http://<device-ip>:8080
```

The runtime reports the address it serves as `web.url` in `config-get`, and the terminal console
(`trust-runtime ui`) shows it on its `Web` line. With `listen = "127.0.0.1:0"` under
`[runtime.web]`, the operating system chooses the port, and `web.url` names it:

```
trust-runtime ctl --project <project-folder> config-get
```

In the Web UI:

- **I/O → Inputs/Outputs** shows live values.
- **I/O → I/O configuration** lets you set driver, mappings, and safe state.

In the hybrid console:

- Type `/io`
- Choose **Read value** to inspect I/O
- Choose **Set value / Force value** to change outputs (debug only)

## What Happens on a Fault

If a fault occurs, the runtime:

- stops the program
- forces outputs to their configured **safe state**
- logs a fault event

Clear the fault by restarting:
```
trust-runtime ctl --project <project-folder> restart cold
```

In the Web UI:

- **Logs → Faults** shows active faults with suggested fixes.
- Acknowledge once you’ve verified the fix.

## Common Errors and Fixes

### “No inputs/outputs mapped”

You see in the Web UI:
```
No inputs mapped yet.
```

Cause: missing `io.toml` or incorrect driver configuration.

Fix:

1. Check that `io.toml` exists in your project folder.
2. If using system I/O, verify `/etc/trust/io.toml` exists.
3. Re-run system I/O setup (if needed): `trust-runtime setup`.
4. Or open **I/O → I/O configuration** and save a driver config.

### “No tasks configured”

You see in the Web UI:
```
No tasks configured yet.
```

Cause: missing `config.st` with a task declaration.

Fix:

1. Ensure `src/config.st` exists.
2. Rebuild: `trust-runtime build --project <project-folder>`.

### “Auth required”

You see in the Web UI:
```
auth required
```

Cause: control endpoint uses token auth.

Fix:

1. In the console (`trust-runtime ui`): `/access start` then `/access claim <code>`.
2. Or provide token: `trust-runtime ui --token <token>`.
3. Over the web interface, pair as Tutorial 16, step 9, shows.

### “Control endpoint unreachable”

You see in the CLI:
```
Error: connect failed
```

Fix:

1. Confirm the PLC is running.
2. Verify the project folder is correct.
3. Check firewall rules if using TCP control.

### “Invalid driver”

You see in the CLI:
```
invalid I/O driver 'spi'. Expected: loopback, gpio, simulated, modbus-tcp, mqtt, or ethercat.
```

Fix:

1. Re-run the wizard: `trust-runtime wizard`.
2. Choose one supported driver: `loopback`, `simulated`, `gpio`, `modbus-tcp`, `mqtt`, or `ethercat`.

### “Permission denied” writing system I/O

You see in the CLI:
```
Error: invalid config 'failed to create /etc/trust: Permission denied'
```

Tip:

1. Run: `sudo trust-runtime setup --force`
2. Or skip system I/O and use project I/O (`io.toml` in your project folder).

## Restart Types

- **Cold**: full reset (safe for maintenance)
- **Warm**: keep RETAIN values

## Update / Rollback

Deploy a new project folder (keeps last two known‑good project folders):
```
trust-runtime deploy --project <project-folder> --root <deploy-root>
```

Rollback:
```
trust-runtime rollback --root <deploy-root>
```

Deployment summary:
```
<deploy-root>/deployments/last.txt
```

## Typical Daily Flow

1) Start PLC  
2) Watch status + I/O  
3) Stop PLC at end of shift  

## Watch Variables (Debug mode)

If debug mode is enabled in `runtime.toml`, you can:

- Add variables in **Program → Variable watch**
- See live values and force values for testing

## If Something Looks Wrong

- Check power and wiring.
- Check I/O status in the UI.
- Check the PLC state and fault:
  ```
  trust-runtime ctl --project <project-folder> status
  ```
- Check recent faults:
  ```
  trust-runtime ctl --project <project-folder> faults
  ```
  Or open **Logs → Faults** in the Web UI.
- Restart cold if needed.
