# `trust.toml`

`trust.toml` at a project's root holds the project's Rust settings: where its Rust crate lies, how the
build checks the time that its Rust POUs take, and its services. In a Rust-first project, whose crate is
the project's own folder, it also declares the configuration: the resource, its tasks, its program
instances, its globals and its I/O bindings. [Rust POUs](../../develop/rust-pous.md) shows each part in
use.

In VS Code, hovering a heading or a setting of `trust.toml` shows what it does. Saving the file brings
the generated declarations in step with it (`trust-dev rust declarations`).

## Example

```toml
[rust]
crate = "rust"                  # the crate's folder inside the project; "." in a Rust-first project

[timing]
profile = "development"         # or "production"
[timing.budgets]                # lower a POU's budget for a target
"FILTER_EMA" = { "riscv32imac-unknown-none-elf" = "40us" }

[services.recipe]
package = "recipe-service"
heartbeat = "500ms"
writes = ["Recipe.target", "Recipe.speed"]
credentials = "secrets/recipe.token"

# A Rust-first project only:
[resource]
name = "Cell"
[tasks.Fast]
interval = "10ms"
priority = 1
[programs.Pal1]
type = "PALLETIZER"
task = "Fast"
[globals]
LineSpeed = { type = "REAL", init = "1.5" }
[bindings]
"Pal1.part_present" = "%IX0.0"
"Pal1.close_gripper" = "%QX0.0"
```

## `[rust]`

| Key | Type | Default | Notes |
| --- | --- | --- | --- |
| `crate` | string | `"rust"` | The folder of the project's Rust crate, inside the project: `rust`, or `.` for a Rust-first project, whose crate is the project's own folder. |

## `[timing]`

The build adds up the budgets of the Rust POUs that each task runs and compares them with the task's
interval ([Time budgets](../../develop/rust-pous.md#time-budgets)).

| Key | Type | Default | Notes |
| --- | --- | --- | --- |
| `profile` | string | `"development"` | `development`: a task whose Rust work may take longer than its interval, or that calls a Rust POU in a loop without a bound, is a warning of `trust-runtime build`. `production`: it stops the build of an image without test programs, and so does a Rust POU that the image's tasks run without a current measurement; the count takes the larger of each POU's budget and its measured time. |
| `budgets` | table | none | For a Rust POU, by its name, the longest that one call may take on a target, by its triple: `"FILTER_EMA" = { "riscv32imac-unknown-none-elf" = "40us" }`. A budget may be lowered below the POU's own `#[budget]`, never raised. |
| `measured` | table | none | The longest call of each Rust POU on each target, which `trust-dev rust bench` writes: `{ longest = <nanoseconds>, code = "<SHA-256>", device = "<device>" }`. A measurement counts for an image built from the same sources, crate, truST version and target only. |

## `[services.<name>]`

One table per service, whose name is an identifier. The build declares a global `<name>_heartbeat : UDINT`
for each, which the runtime advances at each heartbeat of the service
([Heartbeats of services](../../develop/rust-pous.md#heartbeats-of-services)). A setting that is not in
this table is refused, so a misspelt one is not lost.

| Key | Type | Required | Notes |
| --- | --- | --- | --- |
| `package` | string | for `trust-dev service install` | The Cargo package of the service, whose release binary `trust-dev service install` puts under the computer's service manager. |
| `heartbeat` | string | yes | How often the service sends its heartbeat, a duration such as `500ms` or `2s`. |
| `writes` | array of strings | no | The variables that the service may write, by their paths, such as `Recipe.target` or `Line.Levels[2]`; every other variable is the program's own. The build refuses a path that names nothing, a constant, an instance, or a value that a write cannot give as one value (a structure, a union, an array, a reference, a pointer or an interface), and a variable that the service gives twice or that two services give. VS Code underlines such a path as you type. |
| `endpoint` | string | no | The runtime's control endpoint that the service connects to, such as `tcp://127.0.0.1:47800`. Without it, the endpoint that the project's runtime publishes. |
| `credentials` | string | yes | The file of the service's token, relative to the project: create it with `trust-runtime ctl service-token <name> --out <file>`. Keep it out of version control, readable by its owner only (mode 600). |

## Rust-first configuration

These sections declare the configuration of a Rust-first project (`[rust] crate = "."`), from which the
build generates its Structured Text `CONFIGURATION` when `[resource]` is given
([Rust-first projects](../../develop/rust-pous.md#rust-first-projects)). Another project declares its
configuration in Structured Text, and its `trust.toml` may not give `[resource]`. Every name is an
identifier.

| Section | Keys | Notes |
| --- | --- | --- |
| `[resource]` | `name` (required) | The resource's name. |
| `[tasks.<name>]` | `interval` or `event`, `priority` (required) | `interval`: how often the task runs, such as `10ms`, `500us` or `1s`. `event`: the `BOOL` global whose rising edge runs the task once. `priority`: 0 or more; 0 is the highest, as in IEC 61131-3. |
| `[programs.<name>]` | `type`, `task` (both required) | `type`: the `#[trust_program]` of the crate that the instance runs. `task`: the task of `[tasks]` that runs it. |
| `[globals]` | `<name> = { type, init }` | `type` (required): the variable's type as Structured Text writes it, such as `REAL`. `init`: its initial value as text, such as `"1.5"`. |
| `[bindings]` | `"<instance>.<variable>" = "<address>"` | A variable of a program instance bound to a directly represented variable, such as `"%IX0.0"` or `"%QW2"`. |

## Related

- [Rust POUs](../../develop/rust-pous.md)
- [`trust-dev`](../cli/trust-dev.md)
- [`trust-runtime ctl service-token`](../cli/trust-runtime.md)
