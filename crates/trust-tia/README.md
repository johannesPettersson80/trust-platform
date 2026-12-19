# Siemens engineering library

The full host collects the facts described by [specification 53](../../docs/specs/53-siemens-scl-target.md).
Use `siemens plan` to read a source project without generating blocks.
Use `siemens export --draft` to check and write unqualified source files
to a new destination. The host checks generated FBs and DBs together with
the same Rust parser and semantic checks used by `siemens check`.
This crate owns rendering and publication and has no compiler dependency.

For a separate review of a saved preview, use matching builds of the host
and example.

```sh
trust-runtime siemens plan --project examples/siemens_scl_v1 --json > preview.json
cargo run --locked -p trust-tia --example inspect_source < preview.json
```

The example writes an **unqualified draft** to stdout. To save one complete
review, supply the project path and an existing output directory after
`--` in the example command. Choose a directory outside the project.
If `review.json` already exists the command fails without changing it.
The file includes the source model, ordered draft files, tag references,
source map and digests. Only use a fresh preview
of a project you reviewed. This tool cannot authenticate a saved preview or
establish Siemens compatibility. The documents include proposed external
sources and a caller fragment. The fragment has no OB number or hardware
configuration. Tags describe proposed connections. Inventory, access mode,
encoding, restart, transfer boundaries and compilation all need independent
V18 evidence. Keep the results outside the source tree.

No TIA project, simulator, runtime image or device is opened or changed.

## Check an offline diagnostic

Feed the same preview and an explicitly normalized reply to
`inspect_source --messages reply.json`. Use the example's `--` separator
when running through Cargo. The reply contains the `review_sha256` from
the current review and a list of `messages`. Each message has a
`diagnostic` and optional child messages in `children`. See
[the engineering test](tests/draft/review.rs) for byte and UTF-16 examples.
Obtain the compiler's actual coordinate convention before normalizing a
message. A file path alone identifies its block. Unknown positions stay
empty. The reviewer rejects an empty or reversed source range and a block
operand outside the reported block. Recreate the preview after editing
the project so the offsets refer to the current source text.

## Check a counter recording

The fixture checks the instrumented two-instance application in §9.
Use the native simulator's complete line-delimited replies or supply
an independently recorded logic and I/O trace. The input modes stay
separate. Use the actual review digest and confirmed partition number.

```sh
cargo run --locked -p trust-tia --example check_counter -- nominal --host < replies.jsonl
cargo run --locked -p trust-tia --example check_counter -- nominal --recording "$digest" "$partition" < capture.json
```

Select `startup_high` for the four cold activations with P1 high at
startup. Supply (1,0), (1,1), (0,1), (1,0) without a restart. Check
the actual point names, bit addresses and sampled values together.
For restart cases select `nominal`, `reversed`, `doubled`, `reset`, `retained`, `count_only`
or `edge_only`. The latter three exercise restart controls and do not imply
support for generating retained storage. The host reader expects consecutive
request IDs from 1, two input writes per scan, one advance and immediate
variable and image reads. The first advance after restart can reuse the
last input image. Record the observed inputs in either case.

A normalized capture has a `recording` ID, `review_sha256`, an ordered
`logic` array of [activation rows](examples/check_counter/oracle.rs)
and a separate [external capture](examples/check_counter/transfer.rs).
Use the same clock in nanoseconds within each startup. The root order is
Zeta, P1, P2 for the entry counters. Each pair is P1 then P2. Record
`count` and `last_enable` independently from the nested instances.
Missing or mismatched external observations fail the combined check.
Keep the raw files. Matching rows alone cannot qualify a platform.
