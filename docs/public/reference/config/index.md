# Config Files

| File | Use when | Main surface |
| --- | --- | --- |
| `runtime.toml` | runtime timing, web, control, ADS server, mesh, observability, retain | [runtime.toml](runtime-toml.md) |
| `io.toml` | I/O driver/backend and safe-state behavior | [io.toml](io-toml.md) |
| `ads.toml` | Beckhoff ADS client import of TwinCAT symbols into generated ST globals | [ads.toml](ads-toml.md) |
| `opcua_client.toml` | OPC UA client: nodes of OPC UA servers read into, and written from, ST globals | [opcua_client.toml](opcua-client-toml.md) |
| `enip.toml` | EtherNet/IP client: tags of Logix controllers read into, and written from, ST globals | [enip.toml](enip-toml.md) |
| `s7.toml` | Siemens S7 connections and the points the PLC reads or writes | [S7](../../connect/external-systems/s7.md) |
| `device.toml` | Settings kept on the controller, including the network and control port | [Device settings](../../hardware/device-toml.md) |
| `security/deploy-keys.toml` | Deployment keys, stored at the configured keyring path | [Runtime settings](runtime-toml.md) |
| `simulation.toml` | disturbances, couplings, injected faults, timing experiments | [simulation.toml](simulation-toml.md) |
| `plant.toml` | equipment instances, settings, dependencies and signals | [Change a setting](../../connect/communication-panel.md#change-a-setting) |
| `trust-lsp.toml` | project settings, include paths, dependencies, vendor profile | [trust-lsp.toml](trust-lsp-toml.md) |
| `fleet.toml` | the runtimes that this computer manages under a fleet root | [fleet.toml](fleet-toml.md) |
| `trust.toml` | a project's Rust crate, time budgets, services, and a Rust-first project's configuration | [trust.toml](trust-toml.md) |
| `hmi/screen.toml` | Display, languages, colours and navigation | [HMI Builder](../../develop/hmi-builder.md) |
| `.trust-runtime/devices.toml` | what the search looks for, what it ignores, the computers on the canvas, and the runtimes elsewhere that the project is for | [Find what is there](../../connect/communication-panel.md#find-what-is-there) |
| `registry.toml` | Visibility and access for an existing registry | [Package registry](../../develop/package-registry.md) |
| runtime-cloud profile files | runtime-cloud fleet or site configuration | [Runtime Cloud Profiles](runtime-cloud.md) |
| vendor profile reference | exact accepted vendor profile values | [Vendor Profiles](vendor-profiles.md) |

## Editing them in VS Code

Open [Devices & Connections](../../connect/communication-panel.md#change-a-setting), click the
runtime, the device or the project's name, and open **Settings**. Type a word to find a setting by
its name or its key. A chip keeps its settings on the chip; the other files belong to the project.

The truST extension colours every `.toml` file, so a file reads at a glance: section headings such as
`[runtime.mesh]` stand out in bold, and setting names, text, numbers, `true` and `false`, and comments each
have their own colour from your colour theme. `Ctrl+/` (`Cmd+/` on macOS) comments a line in or out with `#`.

Hover over a heading or a setting in `runtime.toml`, `io.toml`, `simulation.toml`, `ads.toml`, `opcua_client.toml`,
`fleet.toml`, `trust.toml` or `trust-lsp.toml` to see what it is: its
full name, the kind of value it takes, whether the file must give it, what it does, its default and its
allowed values, and a link to the file's page here. The descriptions come from the program that reads the
file, the runtime or, for `trust-lsp.toml`, the language server and the runtime, each saying what it does with a
setting, so they match what each reads. A value, a
comment and a setting that the file does not take, such as a misspelt one, have no hover. An HMI file with one
of these names, such as the page `hmi/pages/io.toml`, is not a configuration file and has none of this. In `trust-lsp.toml`,
a package's setting is named below the name that you give the package, such as `dependencies.MyLib.path`. In `io.toml`, a setting inside a driver's `params` is described by the driver that its
entry names, such as `unit_id` of a `modbus-tcp` driver, `broker` of an `mqtt` driver, `debounce_ms` of a
`gpio` input, `model` of an `ethercat` module, `frequency_hz` of a `pwm` output or `bitrate` of a `can` bus.

A setting that names a variable of your program links the name to the variable's declaration: hover over the name to
see what hovering the declaration in its Structured Text source shows, and Go to Definition (`F12`) opens the source at
the declaration. These are the names of the mesh's `publish` and the values of its `subscribe`, the `path` of each HMI
write rule, the `variable` of each alert and the OpenOT producers in `runtime.toml`, the `tag` of each mapping of an
`mqtt` driver in `io.toml`, the `var` of each point in `opcua_client.toml` and `ads.toml`, each command source and
feedback target of a plant in `simulation.toml`, and each variable that a service may write, its `writes` in
`trust.toml`. Each is read as the runtime, or for `trust.toml` the build, reads its setting:

- an MQTT `tag` names a program instance and its variable: in the example `communication/mqtt_traffic_light`,
  `MainInstance.Green` names `Green` of the program that `config.st` runs as `PROGRAM MainInstance WITH MainTask :
  TrafficLight;`;
- a point's `var` names a global variable: in the example `communication/ads_line1`, `line1_temp` names the global
  that `trust-runtime ads import-symbols` wrote to `src/generated/ads_generated.st`. In `opcua_client.toml` it may
  also begin with `global.`;
- in the mesh, a name may go below a variable to a member or an array element, `Main.Tank.Level` or
  `Main.Levels[2]` (an element goes to its array), and a variable's name alone, `Speed`, names the variable of the one
  program instance that declares it, where no global has the name. The name before a `subscribe` value, such as
  `"Plant-1:TempA"`, is the other runtime's, and links to nothing;
- a write rule's `path` in `[[runtime.web.hmi.write]]` names a point that the runtime HMI writes, as an HMI binding
  names it: a global, a program instance, or a variable, a member or an element below one, such as `Tank.Setpoint`
  in the example `hmi_tank_level`. A `path` that ends with `.*`, such as `Main.Tuning.*`, names what comes before
  it, whose points the rule covers, and that may also be a namespace. The spaces around a `path` do not count, as
  for the runtime. A `path` that goes on to a property of a function block's instance, such as `Main.V1.Setpoint`,
  is not underlined, because the runtime HMI writes a property that the program keeps as an alias of a variable;
  a path of another runtime's value, such as `Plant-1:Main.Speed`, links to nothing;
- an alert's `variable` names a value that the historian records, by the name that the historian gives it, such as
  `Main.Speed`, `Main.Tank.Level` or `Main.Levels[1]`;
- an OpenOT producer, in `producer_instance` or `producer_instances`, names a function block instance of a program
  instance, such as `Main.Producer`. In the example `openot_multi_program`, `Filler.OotProducer` names the
  producer that the compiler adds to a program with a variable that has an OpenOT attribute: no source declares
  it, so it has no hover and goes nowhere, but it is not underlined either;
- a plant's command source or feedback target in `simulation.toml` names a variable as the mesh's `publish` does, but
  without an array element: `Main.Command`, `Command` alone where one program instance declares it, or a global of a
  namespace, `GVL_IO.lrLevel`. An address, such as `%QL0`, names no variable. A name that goes on to a property of a
  function block's instance, such as `Main.V1.Setpoint`, is not underlined, because the plant reads and writes a
  property that the program keeps as an alias of a variable. After `pid:`, a feedback target names a controller, an
  instance of the Control library's `PID`, such as `pid:Main.TIC101`, and the name after `pid:` goes to the
  controller's declaration;
- a text of a service's `writes` in `trust.toml` names a variable that the service may write, as the mesh's `publish`
  names one, a member or an element included: in the example `rust_service`, `Heater.price_setpoint` names
  `price_setpoint` of the program that `config.st` runs as `PROGRAM Heater WITH MainTask : HeaterControl;`.

A program instance has the name that the configuration gives it; in a project without a configuration, each program
runs under its own name. A global that a program declares in its `VAR_GLOBAL` is named by its own name, and a global of
a namespace below its namespace, `Utility.Pressure`. A name that names nothing in your program has no variable's hover
and goes nowhere.

Such a name is underlined, and Problems says why, such as ``Program instance `Main` has no variable `Sped`.`` or ``More
than one program instance declares `Mode`: `Backup.Mode`, `Main.Mode`.``. The underline is an error where the runtime
would refuse to start: an MQTT `tag` and a point's `var`; and so it is for an OpenOT producer, which the runtime reads
after each scan and faults at the first, for a plant's command source or feedback target, with which the plant
faults at its first publish, and for a text of a service's `writes`, with which the build refuses the project. In the
mesh, where the runtime runs and leaves the name out, it is a warning, and so it is
for a write rule's `path`, which then covers no point: ``The program declares no global variable, program instance or
namespace `Lop`. The rule covers no point.``, and for an alert's `variable`, as the alert then never fires. A name of
something that its setting does not take is underlined too, such as a global in an MQTT `tag`, and so is a name of a
function block's or a program's instance, which holds no value of its own, except in a write rule's `path`, where an
instance is the point whose method commands the rule governs, and in a producer, which names a function block's
instance. A `subscribe` value that names a constant is underlined as a warning too, because the runtime refuses each
sample for it: `` `Main.Limit` is a constant: the runtime refuses each sample for it. ``. An MQTT `tag` names the
variable with its program instance, so a variable's name alone is underlined with the name to write: `` `Speed` leaves
out its program instance: write `Main.Speed`. ``. The underline follows your program as you type in its sources, and
goes as soon as a source declares the variable.

An alert's `variable` is underlined as well where it names a value that the alert does not compare with its limits,
because the alert then never fires: where the historian records the value as text, a STRING, a character or an
enumeration's value, ``The historian records `Main.BatchId` as text, which an alert does not compare. The alert never
fires.``; in `allowlist` mode, where no `include` entry records it, an entry written with an escape counting as the
runtime reads it, ``No `include` entry records `Main.Speed`.``;
where it differs from the name that the historian records only in letter case, which counts for an alert,
``Letter case counts: the historian names it `Main.Speed`.``; and where it names a structure or an array, whose values
the historian names each on its own, ``The historian names the values below `Main.Tank` by their own names, such as
`Main.Tank.Level`.``. As for `include`, this is told only where the editor lists the names that the historian
records.

A plant's command source or feedback target is underlined as an error as well where the plant would fault at its first
publish: where it names a variable whose value the plant does not convert to a number or from one, such as a string, a
time, an enumeration's value, a structure or an array, ``A plant converts only a `BOOL`, an integer, a bit string,
`REAL` or `LREAL`, and `Main.Label` is none.``; and after `pid:`, where it names no instance of the Control library's
`PID`, `` `Main.Speed` is no instance of the Control library's `PID`. ``, or a `PID` from a Control library older than
the plants' extension, `` `Main.TIC101` is a `PID` without the simulation members `HeldMeasurement` and
`MeasurementHeld`. ``.

A text of a service's `writes` is underlined as an error as well where the build would refuse the project with it
(Problems shows the build's reason in the editor's words): where it names a constant, `` `Main.Limit` is a constant: the
build refuses a service that writes it. ``; a value that a service's write cannot give as one value, a structure, a
union, an array, a reference, a pointer or an interface, `` `Main.Recipe` is a structure; a service writes a variable
of an elementary type, an enumeration or a subrange. ``, so name its members or its elements instead; and a variable
that the service, or a service before it in the file, gives already, also by another spelling, such as `MAIN.TARGET`
for `Main.target`, or `Speed` alone for `Main.Speed`: `` `[services.recipe]` writes this variable already, as
`Main.target`: a variable has one service that writes it. ``. A text that the build does not read as a path, such as
`Main. Speed` with its space, is underlined as a name that names nothing.

Such a name follows a rename in your program's sources. Renaming (`F2`) a variable, a member, a program instance, a
global or a namespace renames it in each name of these files that names it, part by part, and changes nothing else in
the file: renaming the program instance `Main` to `Line1` changes `Main.Tank.Level` to `Line1.Tank.Level` and a plant's
`pid:Main.TIC101` to `pid:Line1.TIC101`, and leaves `Speed`, a variable's name alone; renaming the member `Level`
changes it to `Main.Tank.Height`; renaming the global `TempA` changes `global.TempA` to `global.TempB`. A write rule's
`path` keeps the spaces around it and its closing `.*`: renaming the array `Tanks` to `Vessels` changes `"Main.Tanks.*"`
to `"Main.Vessels.*"`, and renaming the program instance `Filler` changes `Filler.OotProducer` to follow it. Find All
References (`Shift+F12`) on the variable lists these names beside its references in the sources. A name that names
nothing, or that its setting does not take, such as a member in an MQTT `tag`, stays as it is, and so does the name
before a `subscribe` value, the other runtime's. The files are those in the folder of your runtime project, the folder
with `runtime.toml` above the source, and in each workspace folder's runtime project, as the editor holds them where
they are open.

The glob patterns of `runtime.toml` that choose what a server publishes, or what the historian records, show what they
match: `expose` in `[runtime.opcua]`, `expose` and `writable` in `[runtime.ads_server]`, and `include` in
`[runtime.observability]`. Hover over a pattern to see how many names it matches of those that its server can publish,
or that the historian can record, and which, one on each line: in the example `communication/opcua`,
hovering `"TankLevel"` in `expose` shows **Matches 1 of the 2 variables that the OPC UA server can publish** and
`TankLevel`. The names are the server's own: the OPC UA server's are the globals by their names and each program
instance's own variables as `Instance.Variable`; the ADS server's are its globals as `global.Name`, or
`Plant.global.Name` with `symbol_namespace = "Plant"`, and `writable` matches those that `expose` publishes. A variable
that its server does not publish, such as a structure for the OPC UA server or a function block's instance, is not
among them (see [runtime.toml](runtime-toml.md)). The hover lists at most 20 names, then how many more there are.

A pattern that matches nothing is underlined as a warning, because its server publishes nothing for it:
``No variable that the OPC UA server can publish matches `Main.Spd*`: the server publishes nothing for it.``. Letter
case counts in a pattern, so where a name differs from the pattern only in case, the message names it:
``No variable that the OPC UA server can publish matches `main.speed`: the server publishes nothing for it. Letter case
counts: `Main.Speed` differs from it only in case.``. A pattern with a `%`, which only the address of a directly
represented variable such as `%IX0.1` holds, shows no list and is not underlined. Nor does a pattern written with an
escape or as a multi-line string, such as `"global.\u0054empA"`, but it counts as the runtime reads it, `global.TempA`:
`writable` matches the globals that such a pattern of `expose` publishes. Like a name's, the list and the underline
follow your program as you type in its sources.

The historian's names are each value that it records: a structure's or a function block's members, `Main.Timer.Q`, and
an array's elements, `Main.Levels[1]`, as well as the variables (see [runtime.toml](runtime-toml.md#runtimeobservability)).
An `include` entry chooses what the historian records only while `mode = "allowlist"`: it is underlined when it records
nothing, ``No variable that the historian can record matches `Main.Lvl*`: the historian records nothing for it.``, and
while `mode` is `all`, the default, its hover adds that the historian records every variable. A program that holds more
than 100,000 values, counting each value of a variable, member or element, each element as one at least, and each
instance, shows no list for `include`.

As you type in these files, VS Code suggests what the place takes, from the same descriptions; `Ctrl+Space` asks for
the suggestions at any place:

- on a line that begins with `[`, the file's sections by their full names, such as `[runtime.web]`, and each list of
  sections with its double brackets, such as `[[resource.tasks]]`. A section that the file has already is left out,
  except one that each entry of a list may have, such as `[plants.parameters]` of a `[[plants]]` entry;
- where a setting's name goes, the settings of the section that it does not give yet, each with the kind of value it
  takes, whether the file must give it, and its hover. Choosing one writes `name = `, and for a setting with fixed
  values, `true` and `false`, or a default, its values are suggested next. A setting that takes a section, such as a
  driver's `params`, is written `params = { }`, and one that takes a list of sections, such as a plant's `actuators`,
  `actuators = [{ }]`, with the cursor inside the braces; in a driver's `params`, the driver that the entry names
  suggests its own settings;
- after a setting's `=`, its values: its fixed choices, each with what it means, such as `"peer"`, `"client"` and
  `"router"` for `role` in `[runtime.mesh]`; `true` and `false`; and its default, which is marked and selected first,
  such as `"0.0.0.0:5200"` for the mesh's `listen`.

While `runtime.toml`, `io.toml`, `simulation.toml`, `ads.toml` or `opcua_client.toml` is open, VS Code shows what the
runtime refuses in it as an error, in the runtime's own words, in the file and in Problems, and updates it as you type.
It is the check that Compile makes of the file, so the error goes when the file passes it:

- a text that is not TOML, such as one without its closing `"`, is marked where TOML's reading stops;
- a setting that the file does not take, such as a misspelt one, is marked on its name, and a value of the wrong kind,
  such as `cycle_interval_ms = "ten"`, on the value;
- a setting that a section leaves out is marked on the section's heading;
- a value that the runtime refuses is marked on the setting that the message names: `cycle_interval_ms = 0` shows
  `resource.cycle_interval_ms must be >= 1` on `cycle_interval_ms`, and an empty name of the second driver in `io.toml`
  shows `io.drivers[1].name must not be empty` on that driver's `name`, as the runtime counts the drivers from 0;
- a text in a list that the runtime refuses is marked on that text: a plant's `command_sources = ["Main.Levels[1]"]`
  in `simulation.toml` shows `plant command is neither an address nor a program variable: 'Main.Levels[1]'` on
  `"Main.Levels[1]"`, because a plant reads a variable without an array element.

One error shows at a time, the first that the runtime finds; once you fix it, the next one, if there is one, shows. The
error goes when the file closes. A check that needs more than the file, such as whether the program declares the
resource that `runtime.toml` names, comes with Compile and Start. While one of these files or `trust-lsp.toml` shows an
error, Start, Update and Debug wait for the fix, with a reason that names the file, such as `Fix io.toml to start.`
(`to update.`, `to debug.`), as after a Compile that refuses the file. Errors in several of them are named together:
`Fix runtime.toml and io.toml to start.`.

truST changes the file only when you choose a suggestion, and adds nothing else to it beyond these errors and the
warnings that it reports for `trust-lsp.toml`. Another extension's formatting of TOML files works as before, and its
suggestions show beside truST's.

## Comments in the examples

The configuration files of the examples and tutorials say what they are, also where no hover helps, such as in a
terminal on a device, in the Web IDE or on GitHub. Their first line names the file, says what it holds and links its
page here, and a line directly above each section says what the section is, the first sentence of its description:

```toml
## runtime.toml: the runtime's settings. Reference: https://johannespettersson80.github.io/trust-platform/reference/config/runtime-toml/
## Identifies the file format of this `runtime.toml`.
[bundle]
version = 1

## The resource this runtime runs.
[resource]
name = "Main"
cycle_interval_ms = 100

## The built-in web server.
[runtime.web]
enabled = true
```

A list of sections, such as `[[resource.tasks]]`, has the line above its first entry. These lines begin with `##` and
come from the same descriptions as the hover; the other comments, which begin with `#`, are the example's own.
