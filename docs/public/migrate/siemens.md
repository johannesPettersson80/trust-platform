# Siemens

The `siemens` preset keeps IEC execution rules. Use the read-only preview
to inspect a project before migration. The PLCopen v1 adapter exports
source files for manual review in TIA Portal. An offline draft or a
matching schedule cannot establish that the project compiles or that
the target samples and transfers I/O at the required times.

| If the issue is... | Treat it as... |
| --- | --- |
| SCL syntax or formatting | vendor profile work |
| missing Siemens symbols | vendor-library stub work |
| device/task/runtime behavior | hardware/config modeling and validation |

## Compatibility Baseline

--8<-- "docs/guides/SIEMENS_SCL_COMPATIBILITY.md:3"

## TIA Import Tutorial

--8<-- "docs/guides/SIEMENS_TIA_SCL_IMPORT_TUTORIAL.md:3"

## Related

- [Specification 53 Siemens SCL and TIA Portal](../reference/specifications/53-siemens-scl-target.md)
- [Migration While Programming](index.md)
- [Vendor Profiles](../develop/vendor-profiles.md)
- [Vendor profile examples](../examples/vendor-profiles.md)
