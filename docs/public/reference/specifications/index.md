# Specifications

The public reference pages below render the maintained spec sources under
`docs/specs/`. That keeps the full spec text searchable in the docs site
instead of sending readers to GitHub.

## Which spec should you open?

| Question | Open |
| --- | --- |
| “What does IEC Structured Text itself allow?” | the language chapters `01` through `09` |
| “How does truST execute ST programs?” | [10 Runtime Semantics](10-runtime-semantics.md) and [44 Native Execution](44-native-execution.md) |
| “How does the runtime support STM32 and ESP32?” | [34 Runtime Portability](34-runtime-portability.md) |
| “How is the runtime platform structured?” | [11 Runtime Engine](11-runtime-engine.md) |
| “How is a program compiled into an image, and how does the image run?” | [44 Native Execution](44-native-execution.md) |
| “How do POUs written in Rust work?” | [48 Rust POUs](48-rust-pous.md) |
| “How does debugging behave?” | [13 Debug Adapter](13-debug-adapter.md) |
| “How does the editor/LSP layer behave?” | [14 LSP](14-lsp.md) |
| “How does ladder fit into truST?” | [15 Ladder Diagram](15-ladder-diagram.md) and [16 Ladder Profile truST](16-ladder-profile-trust.md) |
| “How do the visual editors map onto one runtime model?” | [17 Visual Editors Runtime Unification](17-visual-editors-runtime-unification.md) |
| “What is the current SFC scope?” | [SFC Profile](sfc-profile.md) |
| “How are CONFIGURATION / RESOURCE / TASK declarations modeled?” | [18 Configurations, Resources, and Tasks](18-configurations-resources-tasks.md) |
| “What files make up a truST project?” | [19 Project Model](19-project-model.md) |
| “What is the machine-facing runtime contract?” | [20 Agent API v1](20-agent-api-v1.md) |
| “What is the deterministic harness wire protocol?” | [21 Harness Protocol](21-harness-protocol.md) |
| “How do source discovery and project-scoped commits behave?” | [22 Developer Workflows](22-developer-workflows.md) |
| “Which connector status values are canonical?” | [23 Connector Status](23-connector-status.md) |
| “What evidence is required for release claims?” | [24 Release Evidence](24-release-evidence.md) |
| “How are MQTT tag mappings configured and published?” | [32 MQTT I/O](32-mqtt-io.md) |

Use specification pages for exact behavior and contracts. Use [Program](../../develop/index.md)
for task-oriented programming docs.

## Specification Set Overview

### Language

- [01 Lexical Elements](01-lexical-elements.md)
- [02 Data Types](02-data-types.md)
- [03 Variables](03-variables.md)
- [04 POU Declarations](04-pou-declarations.md)
- [05 Expressions](05-expressions.md)
- [06 Statements](06-statements.md)
- [07 Standard Functions](07-standard-functions.md)
- [08 Standard Function Blocks](08-standard-function-blocks.md)
- [09 Semantic Rules](09-semantic-rules.md)

### Runtime

- [10 Runtime Semantics](10-runtime-semantics.md)
- [11 Runtime Engine](11-runtime-engine.md)
- [12 Bytecode](12-bytecode.md) (superseded by 44)
- [34 Runtime Portability](34-runtime-portability.md)
- [44 Native Execution](44-native-execution.md)
- [48 Rust POUs](48-rust-pous.md)

### Tooling

- [13 Debug Adapter](13-debug-adapter.md)
- [14 LSP](14-lsp.md)

### Visual Editors

- [15 Ladder Diagram](15-ladder-diagram.md)
- [16 Ladder Profile truST](16-ladder-profile-trust.md)
- [17 Visual Editors Runtime Unification](17-visual-editors-runtime-unification.md)
- [SFC Profile](sfc-profile.md)

### Integration

- [18 Configurations, Resources, and Tasks](18-configurations-resources-tasks.md)
- [19 Project Model](19-project-model.md)
- [20 Agent API v1](20-agent-api-v1.md)
- [21 Harness Protocol](21-harness-protocol.md)
- [22 Developer Workflows](22-developer-workflows.md)
- [23 Connector Status](23-connector-status.md)
- [24 Release Evidence](24-release-evidence.md)
- [32 MQTT I/O](32-mqtt-io.md)
- [53 Siemens SCL and TIA Portal](53-siemens-scl-target.md)

## Published Source Index

This public site publishes the specifications listed above. Later internal
contract specifications remain maintained in `docs/specs/` but are not part of
the public reference set.
