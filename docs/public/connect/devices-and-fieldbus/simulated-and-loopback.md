# Simulated And Loopback

## Which one should you start with?

| Driver | Start with it when | What it proves |
| --- | --- | --- |
| `loopback` | you want the fastest `%Q -> %I` local feedback path | mappings and basic runtime control work |
| `simulated` | you want software-only process behavior without hardware | runtime, scenarios, and test workflows work |

## Why start here

- fastest path to first success
- safest early commissioning loop
- ideal for tests and agent-driven workflows

## Minimal loopback config

```toml
[io]
driver = "loopback"
params = {}

[[io.safe_state]]
address = "%QX0.0"
value = "FALSE"
```

## Minimal simulated config

```toml
[io]
driver = "simulated"
params = {}

[[io.safe_state]]
address = "%QX0.0"
value = "FALSE"
```

## Watch an input change

Use a runtime that runs the project’s I/O drivers for this exercise. In a
WebAssembly host, the host supplies the inputs and receives the outputs.
It replaces the simulated driver and rejects an enabled loopback driver.

In **Devices & Connections**, click **Simulated I/O** inside the runtime's card
and open its **Settings**. Set **The inputs** to **Count up**, **Inputs** to 8
and **Every (ms)** to 1000. Save and restart the test program. An
input byte at `%IB0` counts from 0 to 255, advancing once per second of
PLC time. Pausing the PLC freezes the count. A scan that skips periods
shows the value for the current period.

| Driver | Mode | What appears in the inputs |
| --- | --- | --- |
| Simulated | `static` | Values set by the operator or the simulated plant |
| Simulated | `counter` | The period number, with the low bit at %IX0.0 |
| Simulated | `random` | A repeatable sequence of test values |
| Loopback | `mirror` | The preceding output image on every scan |
| Loopback | `hold_last` | The last output sampled at the configured interval |

Counts are in bits. With 10 input points the driver can change byte 0
and bits 0 and 1 of byte 1. The other bits keep their values. Loopback
uses only points present on both sides. A missing count uses the available
width. Zero disables copying on that side. The period applies to
`counter`, `random` and `hold_last`. It defaults to 10 ms.

## Transitioning to real hardware later

1. keep the same ST logic and `VAR_CONFIG` mapping
2. replace the driver/backend in `io.toml`
3. preserve safe-state outputs
4. re-run validate, then commission against the real transport

## Good uses

- tutorials and onboarding
- CI and deterministic test loops
- agent-driven diagnose/build/reload workflows
- early HMI or runtime-cloud integration without hardware

## Next

- [Simulation](../../operate/simulation.md)
- [Driver Matrix](driver-matrix.md)
