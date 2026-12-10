# Blockly PLC Examples

Docs category: `docs/public/examples/visual-editors.md`

Visual programming examples for trust-platform using Google Blockly.

## Available Examples

### 1. Snake

- **Files:** `snake-simple-v2.blockly.json`, and the Structured Text the editor generates from it,
  `snake-simple-v2.st` and `snake-simple-v2.visual.runtime.st`
- **Description:** One lit output walks from `%QX0.0` to `%QX0.7` and back, one place every ten scans
  of its 20 ms task, so every 200 ms
- **Hardware:** Beckhoff EK1100 + EL2008 (8-channel digital output), or none: Live Values shows the
  outputs
- **Outputs:** `%QX0.0` through `%QX0.7`

Each scan counts itself in `ticks`, and every tenth scan moves `position` one place: forward while
`backward` is FALSE and back while it is TRUE, turning at 7 and at 0. The variables keep their values
from scan to scan, so the program takes one step per scan and never waits inside one.

### 2. Digital Write Test

- **File:** `test-io-write.blockly.json`
- **Description:** Sets `%QX0.0` with the Digital Write block, to check the editor and a runtime
  connection
- **Outputs:** `%QX0.0`

### 3. LED Blink

- **Files:** `simple-led-blink.blockly.json`, with `simple-led-blink.st` and
  `simple-led-blink.visual.runtime.st`
- **Description:** A timer toggles the LED on `%QX0.0` each time its 500 ms pass
- **Outputs:** `%QX0.0`

The `TON` block named `timer` starts while its own `Q` is FALSE. When its 500 ms have passed, `Q` is
TRUE for one scan: the `if` toggles `led_state`, and in the next scan `NOT timer_q` turns the timer
off, which resets it, so it starts again one scan later. The LED first changes after 500 ms, and each
later half period lasts 500 ms and two scans of the 20 ms task, 540 ms.

### 4. Count Presses

- **Files:** `count-presses.blockly.json`, with `count-presses.st` and
  `count-presses.visual.runtime.st`
- **Description:** The LED on `%QX0.0` lights at the fifth press of `%IX0.0`, and `%IX0.1` resets the
  count
- **Inputs:** `%IX0.0` (count), `%IX0.1` (reset)
- **Outputs:** `%QX0.0`

The `CTU` block named `presses` counts the rising edges of `%IX0.0`, so a press counts once however
long it is held, and its `Q` turns TRUE when the count reaches the 5 in `PV`. `%IX0.1` sets the count
back to 0 and turns `Q` off.

### 5. Sine Wave Level

- **Files:** `sine-wave-level.blockly.json`, with `sine-wave-level.st` and
  `sine-wave-level.visual.runtime.st`
- **Description:** A simulated level follows a sine wave between 0 and 100 %, and the LED on `%QX0.0`
  lights while the level, rounded, is above 75 %
- **Outputs:** `%QX0.0`

Each scan turns `angle` 10 degrees further, and back to 0 when it reaches 360, so one wave takes 36
scans of the 20 ms task, 720 ms. `level` is 50 + 50 × sin(angle): the `sin` block counts degrees, as
Blockly does, and becomes `SIN` of the angle in radians. The `round` block gives the whole number
`rounded_level`: 59 at 10°, 100 at 90°, 50 at 180° and 0 at 270°. The LED is lit from 40° (82) to
140° (82), 11 scans of every 36; at 30° and 150° the level is exactly 75. Live Values shows the LED;
the three variables have no address, so a debug session shows them (see Execute below).

### 6. Traffic Light

- **Files:** `traffic-light.blockly.json`, with `traffic-light.st` and
  `traffic-light.visual.runtime.st`
- **Description:** A traffic light steps every 2 s through four phases (red; red and yellow; green;
  yellow), and one procedure, `show`, sets its three lamps
- **Outputs:** `%QX0.0` (red), `%QX0.1` (yellow), `%QX0.2` (green)

The procedure `show` takes three switches, `red`, `yellow` and `green`, and writes each to its lamp,
so every phase is one call instead of three writes. It becomes the method `show` of the generated
function block, and each call names its arguments: `show(red := TRUE, yellow := FALSE, green :=
FALSE)`. The `TON` named `phase_timer` restarts itself as in the LED blink: the first phase lasts
2000 ms and each later one 2040 ms, two scans of the 20 ms task longer. Each time it elapses,
`phase` counts on and turns back to 0 after the fourth phase, and the `if` calls `show` for the
phase.

## How to Use

### 1. Open in VS Code

1. Open VS Code in trust-platform workspace
2. Install trust-lsp extension (or run in development mode)
3. Open any `.blockly.json` file
4. Blockly visual editor will open automatically

### 2. Edit in Blockly Editor

- **Toolbox (Left)**: Drag blocks to workspace
- **Workspace (Center)**: Arrange and connect blocks
- **Properties (Right)**: Configure variables and metadata
- **Generate Code**: Click button to see ST output

### 3. Execute

A Blockly program runs as Structured Text. Saving the workspace (or **Generate Code**) writes the
companion `<name>.st` and the runtime entry `<name>.visual.runtime.st` beside the file; the editor
has no simulator or hardware mode of its own.

- **Without hardware:** start the runtime entry from the truST sidebar (Run) and watch the `%QX`
  outputs it drives in Live Values, which lists the values that have an address (specification 25
  §4.3). The program's own variables have none: a debug session of the runtime entry shows them in
  its Variables view when it stops at a breakpoint (specification 13).
- **With hardware:** copy the two generated files into the `src/` folder of a project whose
  `io.toml` drives the outputs, for example `examples/hardware_8do`, and build and run it there:

```bash
cd examples/hardware_8do
trust-runtime build --project .
trust-runtime run --project .
```

## Hardware Setup

### EtherCAT (Recommended)

**Required:**
- Beckhoff EK1100 bus coupler
- Beckhoff EL2008 (8-channel 24V digital output)
- EtherCAT-capable network interface

**Wiring:**
```
[PC EtherCAT Port] ──→ [EK1100] ──→ [EL2008] ──→ [8x LEDs/Relays]
                                          │
                                    24V Power Supply
```

**Configuration:**

Edit `examples/hardware_8do/io.toml`:
```toml
[io.params]
adapter = "enp111s0"  # Your EtherCAT interface
```

Find your interface:
```bash
ip link show
```

### GPIO (Raspberry Pi, etc.)

For testing with Raspberry Pi or compatible boards.

Edit `examples/hardware_8do/io.toml`:
```toml
[io]
driver = "gpio"

[io.params]
chip = "/dev/gpiochip0"

[[io.params.outputs]]
address = "%QX0.0"
line = 17  # GPIO17
```

## Block Categories

The converter turns these blocks into Structured Text:

- **PLC I/O:** Digital Write sets a digital output (`%QX0.0 := TRUE`), and Digital Read reads a
  digital input (`%IX0.0`).
- **Logic:** `if` with `else if` and `else`, the comparisons `=`, `<>`, `<`, `>`, `<=` and `>=`,
  `and`, `or` and `not`, and `true` and `false`.
- **Loops:** `repeat while`, `repeat until` and `count with`, and `break out` and `continue with next
  iteration` inside a loop. A loop runs inside one scan, and the scan ends only when the loop does,
  so never loop over the whole program, as `repeat while true` would: the runtime stops a scan that
  does not end with an execution-limit fault, and the task already runs the program again at every
  scan. Take one step per scan and keep the state in variables, as the snake does.
- **Variables:** set and get a variable, and `change by`. A variable keeps its value from scan to
  scan.
- **Math:** numbers, text, the arithmetic `+`, `-`, `*`, `/` and `**`, `square root`, `absolute`,
  `-`, `ln`, `log10`, `e^` and `10^`, `sin`, `cos`, `tan`, `asin`, `acos` and `atan` in degrees, the
  constants π, e, φ, √2 and √½, `round`, `round up` and `round down`, and `is even`, `is odd`,
  `is whole`, `is positive`, `is negative` and `is divisible by`. A number with a decimal point
  becomes a `REAL` (`REAL#2.5`). `/` of two whole numbers divides whole numbers, as in IEC
  61131-3: 5 / 2 is 2 and -5 / 2 is -2, where Blockly shows 2.5 and -2.5. A `REAL` on either side
  makes it a real division, and numbers typed into the block take the type of the variable they are
  set into, so `set x to 5 / 2` gives 2.5 when `x` is a `REAL`. `**` of two whole numbers is a whole
  number. A division by zero, a negative whole exponent and a result too large for its type, such
  as 32767 + 1 in an `INT`, fault the runtime, where Blockly answers Infinity, a fraction or the
  larger number. The roundings give an `INT`, a whole number from -32768 to 32767,
  which mixes with the program's other numbers. `round` takes a half to the even neighbour, so 2.5
  becomes 2, as every conversion of a real number to an integer does in IEC 61131-3 (3 under the
  CODESYS profile). `is even`, `is odd` and `is divisible by` take integer values: a `REAL`, even
  4.0, makes the block a warning, and so does `is divisible by` an empty divisor or 0. A function
  outside its range, such as the square root of a negative number, faults the runtime, where
  Blockly answers NaN, and so does `is divisible by` a variable that holds 0. `is prime` tests a whole
  number up to 2147483647 through a method that the converter adds to the program; a `REAL` makes it
  a warning.
- **Timers and counters:** `TON`, the on-delay timer, and `CTU`, the up-counter. The block's name
  names the timer or counter, which keeps its state from scan to scan; give each block its own name.
  `PT` counts milliseconds, and the variable in `Q` gets the output.
- **Functions:** a procedure, with or without a result, and its calls and `if return`. A procedure
  becomes a method of the generated function block, so it reads and writes the program's variables,
  and may call itself. Its name becomes an identifier (`do something` is `do_something`); a name
  that a variable, a timer or counter, another procedure or a function the converter writes, such
  as `abs`, already has makes it a warning. A parameter takes the type of the values its calls
  pass; one that the procedure changes arrives as `<name>_in`, so its calls name that.
- **Comments:** a comment block becomes a comment.

The toolbox also offers `for each` and the constant ∞, which the converter does not translate yet:
each becomes a comment in the generated Structured Text, with a warning.

## Address Mapping

### EL2008 Digital Outputs

| Output | IEC Address | Description      |
|--------|-------------|------------------|
| DO0    | `%QX0.0`    | First LED/Relay  |
| DO1    | `%QX0.1`    | Second LED/Relay |
| DO2    | `%QX0.2`    | Third LED/Relay  |
| DO3    | `%QX0.3`    | Fourth LED/Relay |
| DO4    | `%QX0.4`    | Fifth LED/Relay  |
| DO5    | `%QX0.5`    | Sixth LED/Relay  |
| DO6    | `%QX0.6`    | Seventh LED/Relay|
| DO7    | `%QX0.7`    | Eighth LED/Relay |

## Creating New Examples

### 1. From VS Code

```
Ctrl/Cmd+Shift+P → truST: New Blockly Program
```

Enter name and save in `examples/blockly/`

### 2. Build Your Program

- Add blocks from toolbox
- Connect blocks logically
- Define variables in Properties panel
- Test with "Generate Code"

### 3. Document

Add entry to this README with:
- Filename
- Description
- Required hardware
- I/O addresses used

## Troubleshooting

### Editor Won't Open

1. Ensure VS Code has trust-lsp extension
2. File must have `.blockly.json` extension
3. Check file is valid JSON

### Hardware Not Responding

1. Check `hardware_8do` backend is running
2. Verify adapter name in `io.toml`
3. Check EtherCAT permissions:
   ```bash
   sudo setcap cap_net_raw+ep $(which trust-runtime)
   ```

### Blocks Don't Generate Code

1. Ensure all blocks are connected
2. Check for incomplete block inputs
3. Review warnings in Code Panel

## References

- [Blockly Developer Guide](https://developers.google.com/blockly)
- [IEC 61131-3 Structured Text](https://en.wikipedia.org/wiki/Structured_text)
- [trust-platform Documentation](../../README.md)
- [Blockly Editor README](../../editors/vscode/src/blockly/README.md)

## License

MIT OR Apache-2.0
