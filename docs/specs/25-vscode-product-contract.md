# VS Code Product Contract

Status: normative truST product specification for the shipped VS Code
extension.

This document owns the user-facing shell, Live Values, Devices & Connections,
onboarding, libraries, Control Studio placement, and visual-editor
presentation contracts. The HMI Builder is specified in
`docs/specs/39-hmi-builder.md`.
It is a truST product specification, not an IEC 61131-3 semantic rule.
Reviewed choices that resolve earlier product-plan conflicts are recorded in
`docs/PRODUCT_DECISIONS.md`.

The behavior for creating, configuring, and observing simulated plants inside
Devices & Connections is owned by
[`47-vscode-plant-simulation-ui.md`](47-vscode-plant-simulation-ui.md).
The loop-specific monitoring, experiment, identification, tuning, and
validation behavior of Control Studio is owned by
[`35-vscode-control-studio.md`](35-vscode-control-studio.md).

The words MUST, MUST NOT, SHOULD, and MAY are normative. Static source-contract
tests establish behavior-lock wiring only. They do not by themselves prove
rendered layout, keyboard operation, accessibility, contrast, a produced VSIX,
or a live runtime journey; those claims require the corresponding rendered,
package, or end-to-end evidence.

## 1. Product shell and command exposure

### 1.1 Supported surfaces

- The user-facing runtime/device graph MUST be named
  `Devices & Connections`; its command title is
  `Open Devices & Connections`. User-facing command titles MUST NOT expose the
  internal name `Network Canvas`.
- The value surface and both active and compatibility HTML titles MUST be
  `Live Values`, not `Structured Text Runtime` or `Runtime Panel`.
- The loop engineering surface MUST be named `Control Studio`; its command
  title is `Open Control Studio`. It is a full editor surface and MUST NOT be
  embedded in Live Values or the Devices & Connections inspector.
- The truST sidebar MUST expose the project destinations in this order:
  `Devices & Connections`, `Control Studio`, `Live Values`, and
  `Libraries`. Control Studio is a permanent first-class destination, not a
  command-palette-only feature. With no open project it remains visible but
  disabled and explains `Open a project to use this.`
- Activating the sidebar destination with an open project MUST invoke the same
  `Open Control Studio` command used by contextual plant and loop handoffs.
  Contextual `Open in Control Studio` actions MUST remain available because
  they preserve the selected plant or loop identity.
- Palette-visible commands MUST use the common truST category and MUST NOT
  embed a `Structured Text:` prefix in the title.
- The namespace refactor MUST be named `Move Structured Text Namespace`. It
  MUST request and apply an LSP workspace edit, create a missing target file
  when needed, and remove an empty file it created if the operation fails.
- The language server decides whether the cursor's line is a `NAMESPACE` or
  `USING` line (the keyword alone, or followed by a space, after the
  indentation, in any letter case), which dotted name a move starts from (the
  one under the cursor, else the line's first), whether a new namespace path
  can be taken (identifiers joined by dots, none a keyword) and its default
  file (`<last part>.st` in one folder per earlier part below the first
  workspace folder), and it offers the quick fix
  `Move Structured Text Namespace` on such a line (`trust-lsp.namespaceTarget`).
- The native Testing welcome area MUST explain an empty Structured Text test
  workspace and direct the user to add a `TEST_PROGRAM` or
  `TEST_FUNCTION_BLOCK`.

### 1.2 Hidden and retired commands

- Commands whose intended route is another product surface MAY remain
  registered for internal invocation, but MUST be hidden from the command
  palette. This applies to opening Live Values, debug start/attach/
  configuration/reload, the warm and cold restarts of the side panel's title
  menu (§6.1), and test execution.
- The legacy Communication and ADS panel commands MUST be absent from command
  contributions, activation events, menus, and the package manifest as a
  whole. No visible editor-title, view-title, or view-item menu may expose
  `Communication`, `Open Runtime Panel`, or legacy ADS panel commands.
- The retired VS Code 3D-twin surface MUST be absent from extension activation
  events, commands, menus, language-model tools, build inputs, compiled
  panel/tool output, and packaged media.
- Hiding a command MUST NOT remove the registered handler needed by F5,
  sidebar actions, or native Testing.

## 2. Discover

- `Search for devices` runs one search (specification 11, "One search, device identity,
  and presence") over every source its origin can run. Each source shows
  `searching`, `{n} found`, `timed out`, or `skipped` with its reason, using the
  reason texts below. `Scan from` chooses this computer or a runtime. The
  per-type checkboxes become an optional `Only search` list, which keeps the
  remembered selection.
- When Run targets A and `Scan from` names B, B supplies the advertised
  protocols and owns the results. Opening a form, editing credentials,
  adding a connection, browsing and importing tags or channels, Save, Test
  and Apply keep that destination. Selecting another Run target does not
  redirect them. Rust names the destination and checks its current scope.
  If B disappears or withdraws support, ask the user to scan again. A scan
  from this computer uses the unambiguous project destination supplied by
  Rust. Never substitute another program when that destination is absent.
- Fieldbus scans (EtherCAT, Modbus RTU) are not part of the automatic search.
  Each runs only after the user confirms a scan of that bus, and the
  confirmation names the bus, the adapter or port, and what the scan does.
- Results appear while the search runs, one card per device with every protocol
  found on it (§5.14).
- Discover MUST offer separate Modbus operations for a known host/port and a
  caller-supplied CIDR subnet; they are optional targets of the search under
  `Known address or subnet`.
- A discovered runtime card MUST show one actionable host/port value, omit a
  visible `tcp://` prefix, and wrap long endpoints.
- Other candidate cards MUST show human-readable protocol, discovery-source,
  and confidence labels rather than backend identifiers.
- Discover MUST use the shared inspector, section, field, input, button,
  message, and disabled-control roles.
- Empty results MUST suggest concrete checks for device power, network
  reachability, port/firewall restrictions, and the supplied address or
  subnet.
- Discover copy MUST NOT use `Field devices`, `origin's local subnet`,
  `connect-only`, `Targeted (needs a host/subnet)`, `Runtime-only`, or
  `Discovery needs a runtime that serves it`. It MUST NOT use raw
  editor-hover-widget colors instead of shared product roles.
- Hardware-origin scans, including EtherCAT and GPIO, MUST remain visible but
  disabled with a reason until the selected runtime origin is attached or has
  `connected`, `running`, or `online` health. A disabled scan is neutral, not a
  primary action.
- A selected stopped runtime disables every runtime-origin scan. EtherCAT and
  GPIO use the reason
  `Start or connect a runtime before scanning EtherCAT or GPIO.`; every other
  scan from it uses `Start or connect {runtime} before scanning from it.`, with
  the runtime's name. With `This computer` selected, EtherCAT and GPIO are
  disabled with `Choose a running runtime for EtherCAT or GPIO scans.` With a
  runtime selected, Computers is disabled with `Choose This computer to search
  for computers.`, since that source runs only on the tool's computer
  (specification 11, "Computers"), and Search does not name it in `only`.
- Adopting a discovered runtime MUST retain its discovered label, refresh the
  fleet topology, and select and focus the adopted runtime node.

- The pane's own actions are the view's `actions` (the old pane's
  `networkCanvas/webview/DiscoverPane.tsx` line numbers are given):
  - `Search` (old `Scan`, line 425; this name is the one this section gives the
    action) starts one search with the origin, the ticked sources and the typed
    known address and subnet. While a scan runs it is disabled with the reason
    `A scan is running. Wait for it to end, or cancel it.` (the old pane gave no
    reason) and reads `Scanning…` (line 425). With no ticked source that the
    origin can scan it is disabled with `Select at least one available scan
    type.` (line 421).
  - `Cancel` (new: the old pane had no cancel) shows only while a scan runs, and
    ends it.
  - `Compare with project` (new) lists what the comparison of a finished search
    with the project says, and reads `Hide comparison` while the lists show (the
    rules below).
  - `Configure ADS ports to scan` (line 295) opens VS Code's settings at
    `trust.ads.discoveryPorts` (`networkCanvasPanel.ts` lines 661-665).
  - Search, Cancel and `Compare with project` are the `search` operation
    (`op.kind` `search`), not a `devicesAct` action. The host posts the operation's
    `request` to `trust-lsp.devicesSearch` with the panel's session. Search adds
    the typed targets as `targets`, and both texts are sent as typed:
    - Search: `{"verb": "start", "origin": <origin>, "params": {"only": [<the
      ticked source IDs>]}, "targets": {"hosts": <the Known address text>, "cidr":
      <the Subnet text>}}`.
    - Cancel: `{"verb": "cancel", "origin": <origin>, "search_id": <the running
      search>}`.
    - Compare with project: `{"verb": "status", "origin": <origin>, "search_id":
      <the finished search>, "change": {"kind": "compare", "shown": <bool>}}`.
    - `<origin>` is `"this_host"` or `{"runtime": <the runtime's item ID>}`, which
      is how `trust-lsp.devicesSearch` reads an origin.

    A blank text is no target. `targets.hosts` holds the Known address as one
    entry, and `targets.cidr` holds the subnet; each follows the rule of its
    `comm.search.start` member (specification 11, "Requests").
  - Before the first search, and after the search is cleared, the pane shows the
    idle view. The host asks `trust-lsp.devicesSearch` with the verb `status` and
    no `search_id`, and the answer's `discover` is that view: the origins, every
    scan choice with its reason (the scan rules above), empty `Known address or
    subnet` inputs, the Search action, and no sources or cards. On the first run
    the choice `ADS and TwinCAT` is ticked where the origin can run it, as the old
    pane's first-run default was (`networkCanvas/webview/DiscoverPane.tsx` lines
    136-150); after that the project's remembered ticks apply (the rules below).
    Where the origin cannot run it, Search is disabled with `Select at least one
    available scan type.`
  - A search that fails at a runtime answers its error reply and also the view's
    `error_text`. The texts are the old pane's, word for word:
    - `unknown_runtime` and `runtime_without_endpoint`, when the origin is no
      longer reachable: `The selected runtime is no longer reachable. Start or
      reconnect it, then scan again.` (`networkCanvas/discoveryController.ts`
      line 126).
    - `runtime_unreachable` with a message that names authentication: `The
      selected runtime rejected authentication for truST runtime discovery. Check
      its auth token. Reconnect or start the selected runtime, then scan again.`
      (`networkCanvas/discoveryErrors.ts` line 8).
    - `runtime_unreachable` with a message that names a timeout: `truST runtime
      discovery timed out on the selected runtime. Reconnect or start the selected
      runtime, then scan again.` (`discoveryErrors.ts` line 11).
    - any other `runtime_unreachable`: `The selected runtime could not complete
      truST runtime discovery. Reconnect or start the selected runtime, then scan
      again.` (`discoveryErrors.ts` line 13).

    The old texts name one protocol, and a search has several, so the runtime's
    own discovery carries the name the old pane gave it, `truST runtime`
    (`discoveryErrors.ts` line 21). A failure that the old pane had no text for,
    such as `search_busy`, keeps only its error reply.
- The headings and labels: `Devices & Connections` (the breadcrumb, line 230),
  `Close` (the close button's name, line 233), `What do you want to find?` (line
  262), `Scan from` (line 275), `Known address or subnet` (line 300), `Advanced
  scan settings` (line 271) and `Runtime hardware scans ⚠` (line 306).
- The help texts: `No discovery is available yet. Load a project or connect a
  runtime that advertises discoverable protocols.` (lines 251-252) when no source
  is listed, and `Choose what to find, then scan. Only the selected device types
  are searched.` (line 257) above the scan choices.
- The notes under the source names (lines 33-49): `network broadcast` (ADS),
  `mDNS` (truST runtimes), `local network scan` (Modbus TCP), `at host` (MQTT and
  OPC UA), `bus enumeration` (EtherCAT) and `local pins on the runtime` (GPIO).
  Serial, USB and Bluetooth had no row in the old pane and have no note. The
  Computers source (specification 11, "Computers"; new) has the note
  `USB network, mDNS, SSH at host`. The choices sit in the groups of the old
  pane: `What do you want to find?` (Computers among them), `Known address or
  subnet` (MQTT, OPC UA) and `Runtime hardware scans ⚠` (EtherCAT, GPIO). The
  note `discoverable` belongs to a protocol that a runtime advertises beyond
  these eleven sources; the view lists it (the rules below).
- A card that is not a truST runtime shows its `Host` (line 379).
- A simulated find carries the mark `Simulated` (new; specification 11,
  "Confidence").
- An empty result is drawn only when a source ran. A search in which every source
  was skipped, such as the search of an older runtime, shows the reason of each
  source and no empty text, so no hardware scan is claimed.
- A status that names a source or a protocol this build does not know leaves that
  part out, leaves out a device whose protocols are all unknown, and shows the
  line `This search reports a source or protocol that this version of truST does
  not know. Update truST to see its results.` (new; the old pane had no such
  case). A find whose confidence this build does not know is left out in the same
  way, and shows the same line.
- The Bluetooth reason is the one that trust-runtime's search catalog gives
  (`trust_runtime::search::BLUETOOTH_UNAVAILABLE`), read from that catalog rather
  than copied.
- The remembered ticks and the Ignore list are per project, in
  `<project>/.trust-runtime/devices.toml` (decision O14), under `[discover]`:
  `protocols` lists the ticked source IDs, and `ignored` lists the device IDs
  that the project ignores. Rust reads and writes the file through one reader,
  which `trust-runtime discover --project` uses too, so the CLI reads the same
  choices (specification 11, "One search"). Without a remembered `protocols`, the
  first run ticks `ADS and TwinCAT` where the origin can run it (old lines 136-150
  and 512-523). A file
  that cannot be read or saved leaves the pane with its text, `The project's
  devices.toml could not be read: {reason}.` or `The project's devices.toml could
  not be saved: {reason}.` (new). A tick or an Ignore with no open project is
  refused with `Open a truST project, so that this choice is remembered.` (new).
- A tick, an Ignore, `Show ignored` and `Compare with project` are each a status request
  of the search with a `change` member, and the answer is the new view: `{"kind": "select",
  "source": <source ID>, "checked": <bool>}`, `{"kind": "ignore", "device":
  <card ID>, "ignored": <bool>}`, `{"kind": "show_ignored", "shown": <bool>}`, and
  `{"kind": "compare", "shown": <bool>}`.
  A tick that cannot run is disabled, drawn unticked and carries no change (old
  `DiscoverPane.tsx` line 191: `checked && !disabledReason`). On a status, a choice
  is ticked when the status names its source; on the idle view the first run ticks
  ADS only. Once the project remembers its ticks, the remembered list decides both.
- Every card offers `Ignore` after its own actions (decision O14; spec §5.14). An
  ignored find leaves the found list until it is undone: with `Show ignored`
  ticked, its card is shown and offers `Stop ignoring` instead. The toggle is
  named `Show ignored`. Decision O14 calls it the toolbar filter; it sits in this
  pane, because the cards it changes are this pane's. The toggle is not
  remembered: it is the panel's own, and every view carries it, unticked until
  the user ticks it.
- The EtherCAT choice shows ⚠ with the title `Can disturb a live bus, so confirm
  before scanning` (old line 204). A Search with EtherCAT ticked asks first:
  `EtherCAT scans the SubDevices on {adapter}. It reads each SubDevice's identity
  in PRE-OP with its process data mapped, and it never brings the bus to SAFE-OP
  or OP. It can disturb a live bus.` (new; the effect is spec 11's source table).
  `{adapter}` is `the adapter {name}` from the origin runtime's EtherCAT
  connection, else `the adapter of the project's EtherCAT driver`. The
  confirmation's buttons are `Search` and `Cancel`. Only that confirmed Search
  posts `confirm_fieldbus_scan: true`, and its `params` keep the `only` list.
  EtherCAT needs the Engineer role (decision O12): from a runtime connection with
  another role the choice is disabled with `Scanning EtherCAT needs the Engineer
  role; this connection has the Viewer role.` (new; the lifecycle's role reasons
  give the same words, `role_needed`).
- An ADS find with no responding port is left out of the cards (old lines
  131-134). When TwinCAT identity was found and no port answered, then at the end of
  the search the ADS source row reads `0 found` (the devices that answered, as
  the old pane counted them, `verified.length`) and carries `TwinCAT identity was
  found, but none of the configured ADS ports ({ports}) responded.` (`discoveryController.ts` lines 237-241). `{ports}` are the
  `trust.ads.discoveryPorts` ports, else `301, 501, 851, 852, 853, 854`
  (`adsDiscoveryPorts.ts`, the default list). Configured ports are sent to the
  search as `ads_ports`.
- An ADS card (old lines 326-373 and 400-408) shows `{n} responding ADS port`
  (singular for one, `ports` for more; old line 345), one button per responding
  port that browses that port's tags of the found device (old lines 358-373 showed
  the ports as chips). Its primary action is `Choose tags` for a new device
  and `Manage tags` for a configured one. Both open the device's tag browser
  directly. When no runtime owns the search, disable adding and explain
  `Add a runtime first, so that the device has a runtime to connect through.`
  A configured device has an ADS connection matching the find's AMS Net ID.
  The project mark below shows this on the canvas.
- The main `Search for devices` preview and the advanced results open the
  same picker for ADS. Each preview action names its destination. Show only
  that program's selected tags, list every responding port and browse a
  responding port first. A previously selected Run target or an older scan
  must not change the destination, the ports or the selected tags.
- ADS tag imports, OPC UA node imports and EtherCAT channel changes write
  the owning project (§5.9). Offer these preview actions only for programs
  with a known project. If none qualifies, explain which project is needed.
  An advanced result for a program without a project shows the same reason.
  Keep live Test and Apply available for protocols that support them.
- Opening the picker, switching ports and closing without choosing tags
  leave the project and runtime unchanged. Do not send an empty connection
  to the runtime. Show every responding port. The first successful tag
  selection on a port creates that port's connection on the scan's owning
  program via ADS symbol import (specification 11, "ADS symbol-import apply
  and merge"). Later selections preserve existing tags, other ports and
  other devices. The picker stays open for more selections. Show an import
  failure at the selection and keep the last confirmed state. The browser,
  including a reopened port, retains the runtime named by the search.
- The project mark (specification 11, "Compare with the project"). A card carries the
  project's view of its device: `project`, a word with its tone, and `differs`, one
  row for each fact that differs. The view compares the finds of the status with the
  connections that the canvas holds, those of the runtimes the panel shows that are
  not disabled, by the function that `comm.compare` runs; the panel reads no project
  file of its own. A connection whose settings name no device the way its driver
  reads them (specification 11, "The project's devices") names none. Only a card with
  a result of Modbus TCP, EtherCAT, MQTT, OPC UA or ADS is marked. Every other card,
  every card while the panel shows no runtime, and a result that the comparison cannot
  judge (a connection named by a host name that no result carries; specification 11,
  "Host names") carry no mark. A mark is not an action: a TwinCAT card offers
  `Manage tags` when the canvas holds the device, as above. An ignored find (decision
  O14) keeps its mark. The marks:
  - `In the project`, tone ok: a connection names the device. A TwinCAT card that is
    in the project and does not differ reads `On canvas` (old line 356) instead.
  - `Not in the project`, tone neutral: no connection names the device.
  - `Differs from the project`, tone warning: the device is in the project and its
    identity differs. One row for each differing fact. Its label is the fact's name,
    `Vendor`, `Product code`, `Revision`, `Position`, `Model` or `Security`, and its
    value is `The project has {configured}; the device reports {found}.`, with
    `nothing` for a fact that the device did not report.
- `Compare with project` (specification 11, "Compare with the project"). The pane's own
  action `compare`, after `Search` and `Cancel` and before `Configure ADS ports to scan`.
  It lists what the comparison of the finished search with the project says. It is a
  status request of the search the pane shows with the change `{"kind": "compare",
  "shown": true}`, and the answer is the view with `compare`, the lists, below the cards
  and the empty text. While the lists show, the action reads `Hide comparison` and asks
  for `"shown": false`; otherwise it reads `Compare with project`. The choice is the
  panel's own, as `Show ignored` is: it is not remembered in the project, and a new
  search clears it, because the lists belong to the search they were asked for. The
  panel compares the finds of the status with the connections that the canvas holds, by
  the function that the marks use, so a list and a mark never disagree; the command line
  and `comm.compare` run the same function on the devices of the project's files. The
  action is disabled, with its reason, in this order: `The panel shows no runtime, so
  there is no project to compare with.` (new) while the panel shows no runtime; `Search
  first, then compare the result with the project.` (new) before any search; `Wait for
  the search to end, then compare it with the project.` (new) while the search runs; and
  `A cancelled search has not looked everywhere. Search again to compare it with the
  project.` (new) after a cancelled search, because a device that a search did not look
  for is not a device that is missing (specification 11). The lists have the heading
  `Compared with the project`, then four lists in this order. Each has a heading, rows,
  and a text that shows in place of the rows when it has none. A row is a label and a
  value:

  | List | Heading | Row label | Row value | Without rows |
  |---|---|---|---|---|
  | Missing | `Configured devices not found` | the protocol: `Modbus TCP`, `EtherCAT`, `MQTT`, `OPC UA` or `ADS and TwinCAT` | the device in words: `{address}, unit {unit ID}` for Modbus TCP, `{model} at position {n} on {adapter}` for EtherCAT, `{host}:{port}` for MQTT and OPC UA, `{AMS Net ID}` with ` at {host}` when the connection names a host for ADS | `Every configured device was found.` |
  | Unused | `Found devices the project does not use` | the title of the device's card | its protocols, joined by `, `, followed by ` at {place}`: `position {n} on {adapter}` for an EtherCAT SubDevice, else the device's first address when its title is not that address | `Every found device is in the project.` |
  | Differs | `Devices that differ from the project` | the title of the device's card; one row for each fact that differs | `{Fact}: The project has {configured}; the device reports {found}.`, with the fact named and `nothing` worded as on the card's own rows (the project mark above) | `No device differs from the project.` |
  | Not compared | `Configured devices not compared` | the protocol, as in the first list | the device in words, then the reason in brackets: `its source did not run in this search`, `its host name is not looked up` or `a search cannot probe this unit ID` | `Every configured device was compared.` |

  An ignored find (decision O14) is never in the second list, and its difference is in the
  third even while its card is hidden. The reasons in the last list are the words of
  `trust-runtime discover --compare` (specification 11); the pane and the command line
  take them from one definition.
- A card's disabled reasons (old lines 334-340 and 385-389, `discoverySession.ts`),
  in this order: `Discovery context changed. Scan again before adding this
  result.` when the search was not started by this panel session; the stale-runtime
  text of spec §2 (`The runtime that found this result is no longer available. Scan
  again before adding it.`) when the origin runtime is no longer shown; and `This
  discovery action is no longer available. Refresh the runtime and scan again.`
  when the origin runtime's `comm.schema` does not advertise the find's protocol
  (only for the protocols that `comm.schema` lists with `discover`).
- A protocol that a runtime advertises beyond the eleven sources (its `comm.schema`
  lists `discover` for it) is an `Only search` choice under `Known address or
  subnet`, named by its advertised label, with the note `discoverable` (old line 94).
  It is ticked, remembered and disabled by the rules of the other choices, so it is
  enabled wherever a scan from that runtime can run. Search names it in `only` as it
  names the eleven sources, but the panel does not send that name to
  `comm.search.start`, which names only the sources of its table (specification 11,
  "One search"). The panel runs it through the origin runtime's `comm.discover` for
  that protocol: once for each Known address, once for the subnet, or once with no
  target when neither is typed (`scope.host` and `scope.cidr`, specification 11,
  `comm.discover`). Its finds join the same search by the rule of specification 11
  ("Devices"): a find whose `params.host` is an address of a device of the search
  joins that device's card, which keeps its ID, and any other find is a card of its
  own, named `dev:ip:{host}` when it has a host. Its source row reads `searching`,
  `{n} found` or `timed out` as the other rows do, and its protocol line on a card
  reads the advertised label. A request that the runtime refuses leaves the row `skipped` with
  the runtime's own error text. A request that cannot reach the runtime leaves the
  row `skipped` with the failure text of this section, with the advertised label in
  place of `truST runtime`: `The selected runtime rejected authentication for {label}
  discovery. Check its auth token. Reconnect or start the selected runtime, then scan
  again.`, `{label} discovery timed out on the selected runtime. Reconnect or start
  the selected runtime, then scan again.`, or `The selected runtime could not complete
  {label} discovery. Reconnect or start the selected runtime, then scan again.`. A
  status that names an unknown source or protocol is still left out, with the update
  line above.

## 3. Examples, project scaffolding, and packaged tools

### 3.1 Curated gallery

- The packaged manifest MUST parse and contain: Empty simulator, Conveyor,
  TwinCAT ADS, Raspberry Pi, and PLCopen Motion single axis.
- A valid top-level manifest MUST retain every valid entry when an individual
  control lesson's `lesson.json` is missing, unreadable, invalid JSON, or fails
  lesson-schema validation. Such an entry remains visible as unavailable with
  a concrete reason and cannot be offered as runnable. A malformed top-level
  manifest remains a gallery load failure; entry-level isolation MUST NOT hide
  catalog corruption.
- The language server decides the gallery (`trust-lsp.examplesCatalog`): it
  reads the packaged `manifest.json` and every control lesson's `lesson.json`,
  checks each lesson's engineering contract (a schema 2 lesson keeps its place
  in the course but is not runnable; schemas 3 and 4 must hold their complete
  contract), and answers each entry's availability with its reason, whether
  the entry can be copied (a starter always, a lesson only while available),
  each entry's program (§3.2), and which lesson ids the learner's progress
  holds: the lesson ids that an earlier version stored (every id the gallery
  still lists with a lesson; ids it no longer lists are dropped), then every
  other lesson whose
  own copy is in the examples folder, or one of whose copies that Copy to
  folder… made still exists (below). It also answers each control lesson's
  copies that Copy to folder… made, in the order they were made, each with
  whether its folder still exists. A record of copies that cannot be read
  leaves its copies out of that answer, which names the problem, and is never
  written over; the gallery shows the problem when it opens. The gallery shows
  that answer.
- Copying a control lesson adapts the copy's README through the language
  server (`trust-lsp.copyExample`): a link whose relative target resolves to a
  lesson of the manifest keeps its text and is followed by
  `(to open it, use truST > Start from example and select Lesson N)`, where N
  is that lesson's `sequence`, else the number of a `Lesson N` link text;
  images, anchors, absolute paths, links with a URI scheme and links to folders
  the manifest does not list stay as written.
- The gallery MUST always expose search plus independent hardware and category
  filters. Filters may be combined. When no result matches, a visible action
  MUST clear the search and both filters.
- Hardware and category filters shall be labelled native select controls, not
  a full wall of tag buttons. They shall retain stable values, combine with
  search, expose a visible result count and remain usable at narrow widths.
  Typing shall preserve search focus; changing a filter shall retain focus on
  that filter. The empty-result reset shall clear all criteria and return focus
  to search so keyboard users can immediately try another query.
- Gallery cards MUST distinguish default execution mode from optional physical
  integration. A card of an example that is not a course lesson MUST display
  `Runs in simulator` when the packaged example's `io.toml` uses the simulated
  driver, as every bundled starter's does; its hardware badge then reads
  `Hardware optional: TwinCAT`, `Hardware optional: Raspberry Pi` (or the
  catalog's other hardware name) or, without hardware, `No hardware needed`. A
  card whose packaged default needs its hardware reads `Requires <hardware>` in
  the warning role, and a course lesson's card reads `No hardware`. The language
  server decides these labels from the packaged example
  (`trust-lsp.examplesCatalog`: `execution`, `hardwareLabel`, `hardwareRequired`),
  and the gallery shows them. These labels describe the packaged default and
  MUST NOT imply physical commissioning or a connected device.
  Existing hardware filter IDs remain stable; optional integration MUST NOT be
  labelled as a prerequisite for starting the simulated example.
- Actual hardware-required badges use the shared warning role. Category identity uses
  stable internal IDs while displaying human-readable names such as `ADS` and
  `Raspberry Pi`.
- Card descriptions MUST contain no more than 80 characters.
- Lesson details MUST retain the full catalog description and the lesson's
  declared objective and expected observation. Their preview MUST contain
  lesson-specific explanatory paragraphs from canonical lesson metadata, not
  only a generic list of section headings. Compact card descriptions shall
  not replace full detail text. Legacy metadata without a specific expected
  observation must be labelled accordingly, not presented as measured evidence.
- One click opens an entry (owner, 8 December 2026: "we shall open a tutorial
  not create any project"). The primary action of an available lesson is
  **Open lesson**, and of every other entry **Open example**; it asks for no
  folder and no name. The language server (`trust-lsp.copyExample`, action
  `open`) answers the entry's own copy, the folder named by the entry's id in
  the examples folder: `truST/Examples` in the user's Documents folder, or in
  the home folder where the system names no Documents folder. The first Open
  copies the packaged entry there whole, a lesson's README adapted as below,
  into a staging folder beside it that moves into place only once complete,
  so the examples folder never holds a partial copy. A move into place that
  the system refuses for a moment, as Windows does while a virus scanner still
  reads a copied file, is tried again for about five seconds. Every later Open
  reopens that copy as the learner left it and never copies over it. An
  unknown entry, an unavailable lesson, a file in the copy's place and an
  examples folder whose path VS Code cannot open are refused with their
  reason, before anything is copied; the extension shows the reason and offers
  Copy to folder…. The answer also names the file to land on (§3.2), by its
  absolute path written with the computer's own separators: the copy's README
  for a lesson and its program for every other entry, while the copy holds that
  file; a copy without it opens with no landing. The extension
  then opens the copy's folder and lands on that file; when the copy is
  already the window's folder, the window stays and lands at once. A lesson
  counts as opened in the learner's progress while its own copy is in the
  examples folder, whatever the window does next.
- **Copy to folder…**, a secondary action of every entry that can be copied,
  on its card in Browse all examples and in a lesson's detail, makes a copy in
  a folder of the learner's choice: it uses native VS Code
  folder and name prompts. Once a lesson's copy is complete, the language
  server records it (`trust-lsp.copyExample`, action `retain`: the lesson's id
  and the copy's absolute folder) before the window opens the copy, in the
  record of copies that §11.6 describes. The lesson then counts as opened in
  the learner's progress while that folder exists, whatever the window does
  next, and a gallery that stays open shows it so, also when the window could
  not open the copy. When the record cannot be written, the window says why in
  a dialog, which the learner closes before the window opens the copy, because
  the window's reload would close a notification unread; then it opens the
  copy. Only acceptance automation may override the
  examples folder (`TRUST_UX_EXAMPLE_HOME`) and the copy's destination, name
  and open-folder answers (`TRUST_UX_EXAMPLE_*`).
- The name of a copy's folder follows the rule of a new project's name (§3.2),
  checked by the language server (`trust-lsp.copyExample`, action `name`); the
  name box shows its reason.
- The repository's catalog (`examples/catalog.json`), which the extension's
  build copies into its package (`npm run build:examples`), passes a packaging
  check that trust-lsp's tests run in CI and in the release guard: every
  catalog entry has a nonblank `id`, `title`, `description`, `path` and
  `hardware`; its path stays inside the examples folder and names a folder; no
  id or path repeats; a control lesson (an id starting with `control-`, or the
  tag `control`) has a `lesson.json` that holds its contract; and the lessons,
  in catalog order, have the sequences 1, 2, 3 … with every prerequisite an
  earlier lesson. The gallery itself keeps a broken lesson visible as
  unavailable (above); the check keeps it out of a release.
- The guide page "Start From An Example"
  (`docs/public/start/start-from-example.md`) names every starter of the
  catalog, each by the title its card shows and with the hardware badge its
  card shows, and no other; trust-lsp's tests compare the page with the
  gallery's answer (26 November 2026: the page named 6 of 18 starters, one by
  an old title).

### 3.2 Runnable scaffold

- Project creation MUST establish one exclusive activation landing destination
  before opening the destination folder: creating, opening or copying a starter
  schedules its program and clears any earlier example README landing. A starter's program is
  `src/Main.st`, or the crate's source of a Rust start (Create Project's
  `focus`, below); a copied example's is the language server's `program`:
  `src/lib.rs` of a Rust-first project (specification 48 RU-65), whose
  `trust.toml` makes the project's own folder its crate, and `src/Main.st` of
  every other. Opening or copying a control
  lesson schedules that lesson's README and clears earlier Main focus. An
  unrelated workspace activation MUST NOT consume this pending destination.
- Pending project landing MUST have one activation dispatcher and one current
  structured intent carrying a unique identity, destination project, landing
  kind and destination file, plus example identity for copied examples. A newer
  intent supersedes an older one. Concurrent activation requests for the same
  intent MUST NOT open it twice. A missing destination shall clear only the
  matching intent and report recovery guidance; an open failure shall retain
  the matching intent for retry. Completing an older request MUST NOT clear a
  newer intent. Existing legacy Main/README keys may be read for migration, but
  newly produced intents shall have one authoritative stored representation.
  That representation MUST read back, in the window that wrote it and in every
  other window of the profile, as it was last written: it is a file in the
  extension's global storage, replaced whole. VS Code's `globalState` does not
  read back so: a window that writes a value 100 to 200 ms after an earlier
  write sees the earlier value for about 150 ms, and keeps it when another
  write follows (VS Code 1.147). An intent that an earlier version left in
  `globalState` moves to the file at the next landing, unless the file holds
  one.
- The unified dispatcher shall migrate legacy handoffs only when their
  destination belongs to the active workspace. A lesson README's parent is
  its project; a starter `src/Main.st` belongs to the parent of `src`. If both
  legacy destinations match, their relative age cannot be recovered: clear
  those ambiguous pending actions, leave all project files untouched, and
  explain how to reopen the desired source or lesson instead of guessing.
- If opening a newly created project folder fails, retain its files and pending
  landing intent. Report that the project was created, name its exact location,
  and offer an explicit Retry opening action. Dismissing recovery MUST NOT retry,
  recopy, overwrite, delete the project, or report that it opened successfully.
  Retrying opens that same folder without repeating project creation.

- Every bundled entry MUST contain `trust-lsp.toml`, `runtime.toml`,
  `io.toml`, `.vscode/launch.json`, `.vscode/settings.json`, and its program,
  which the language server names (`src/Main.st`, or `src/lib.rs` of a
  Rust-first project).
- Each non-control starter MUST also include a source-owned README that is copied
  by the existing example packager. It shall state the first VS Code action,
  expected observable result, simulation mode, physical-hardware boundary and
  relevant existing truST surface. Hardware support claims require separate
  hardware proof; a simulated starter must not imply hardware commissioning.
- The launch file MUST contain a `structured-text` launch configuration named
  `truST Simulator`, use request `launch`, and target an existing source below
  `${workspaceFolder}/src/`.
- The settings file MUST set `debug.showInStatusBar` to `never`; the truST
  sidebar is the product's run-target surface.
- Create Project MUST produce that native simulator launch/settings contract,
  targeting `${workspaceFolder}/src/config.st`. `trust-runtime new --parent
  <folder> --name <name> [--force] --json` writes the project, and the
  extension only prompts for the folder and the name, opens the folder and
  focuses `src/Main.st`. The name box opens with the suggestion
  `my-st-project` selected and without a message; the extension does not check
  the name, and shows the command's message when the command refuses it. The
  command trims the name and checks that it is one
  plain folder name on every platform, so the project folder is always inside
  the parent folder: not empty, not `.` or `..`, no path separator, no drive
  prefix or other character that Windows refuses in a name (`: * ? " < > |`
  and control characters, so `C:x` is refused), no final dot, and not a device
  name that Windows reserves (`CON`, `PRN`, `AUX`, `NUL`, `COM1` to `COM9`,
  `LPT1` to `LPT9`, in any case and with or without an extension). It writes
  `src/Main.st` (an empty `PROGRAM
  Main`), `src/config.st` (`CONFIGURATION Config`, `RESOURCE MainRes ON PLC`,
  `TASK MainTask (INTERVAL := T#10ms, PRIORITY := 1)`, `PROGRAM MainInstance
  WITH MainTask : Main`), `trust-lsp.toml` (`include_paths = ["src"]`),
  `runtime.toml` (resource `MainRes`, the resource of `src/config.st`, which a
  build requires, specification 11 §6.8.1d; 10 ms cycle; the web server on for
  this computer at `127.0.0.1:8080`, so a deployed HMI opens at once; discovery,
  mesh and observability disabled and the mesh without a token; RETAIN values
  kept in `retain.bin`; watchdog disabled; fault policy `halt`; and
  `[runtime.control]` without an endpoint, specification 11 §6.8.0a), `io.toml`
  (the `simulated` driver), `.vscode/launch.json`,
  `.vscode/settings.json` and a `.gitignore` that lists `/.trust-runtime/` and
  `/build/`, the folder the project's builds write.
  With `--force` the other files are overwritten, but an existing
  `.gitignore` is kept and only gains each of these lines that it lacks: the
  `/.trust-runtime/` line when no line ignores that folder yet.
  It prints `{"project","focus"}`, or `{"error":{"code","message"}}` with a
  non-zero exit, where `code` is `name`, `exists` (an existing non-empty
  folder without `--force`; the extension asks before running again with
  `--force`), `not-directory` or `io`. The `network_canvas_demo`
  acceptance fixture MUST provide the same native simulator launch target.
- Create Project offers three starts (specification 48 RU-51): **Structured
  Text**, the project above; **Structured Text with Rust**, that project with a
  Rust crate (`trust-runtime new ... --rust`); and **Rust-first**, a Rust-first
  project (specification 48 §14, `--rust-first`). The extension asks for the
  start before the folder and the name, offers the name `my-st-project`,
  `my-rust-project` or `my-rust-cell` for the start chosen, and opens the file
  that `focus` names, the crate's source in a Rust start. The command writes
  every file of a start, so that the project builds as it is created, with no
  Rust of the user's (specification 48 RU-76):
  - The crate's `Cargo.toml` names the package after the project: its name in
    lower case, with one `-` for each run of characters other than ASCII
    letters, digits and `_`, without a `-` or `_` at either end; `plc` for a
    name that is then empty, `plc-` before one that starts with a digit, and
    `-plc` after a name
    that cargo refuses as a package's (a Rust keyword, `std`, `core`, `alloc`,
    `test`, `proc_macro`, `proc-macro`, `build`, `deps`, `examples` or
    `incremental`). The package is edition 2024 and depends on `trust-plc` at
    exactly the release's version (specification 48 RU-08); the crate's root
    starts with `#![cfg_attr(not(test), no_std)]` and `#![forbid(unsafe_code)]`.
  - `rust-toolchain.toml` at the project's root names the Rust version that the
    toolchain bundle's compiler is, the devices' module targets
    (`riscv32imac-unknown-none-elf`, `thumbv8m.main-none-eabihf`) and the
    component `rust-src`, so that a user's own rustup gives rust-analyzer and
    `cargo test` the compiler of the build (specification 48 RU-77).
  - `.gitignore` also lists the folder where a user's own cargo builds the
    crate (`/rust/target/`, or `/target/` in a Rust-first project); an existing
    `.gitignore` gains each line it lacks.
  - The generated Structured Text is what `trust-dev rust declarations` writes
    for the crate and `trust.toml` (specification 48 RU-24, RU-67).
  - `--rust` writes the files of the Structured Text start, `src/Main.st`
    calling the crate's function block, and the crate in `rust/`:
    `rust/Cargo.toml`, `rust/src/lib.rs` with the function block `FILTER_EMA`
    of specification 48 RU-22 (an exponential moving average: `y` follows `x`
    by `alpha`, 0.1 unless the call gives another, of the gap at each call, and
    takes `x` at the first), and `src/generated/rust_pous.st`. `src/Main.st`
    declares `Raw` and `Smoothed` (`LREAL`) and `Filter : FILTER_EMA`, and runs
    `Filter(x := Raw, alpha := 0.1); Smoothed := Filter.y;`. `focus` is
    `rust/src/lib.rs`.
  - `--rust-first` writes the crate at the project's root: `Cargo.toml`, and
    `src/lib.rs` with the program `MAIN`, which switches its output `lamp` on and
    off every 50 runs, half a second on its task; `trust.toml` with
    `[rust] crate = "."`, the resource `MainRes`, the task `MainTask` every
    10 ms with priority 1 and the program instance `MainInstance` of `MAIN` on
    it; the generated `src/generated/trust/rust_pous.st` and
    `src/generated/trust/configuration.st`; and `runtime.toml`, `io.toml`,
    `trust-lsp.toml` and `.vscode/settings.json` as the Structured Text start
    writes them, with `.vscode/launch.json` targeting
    `${workspaceFolder}/src/generated/trust/configuration.st`. It writes no
    `src/Main.st` and no `src/config.st`. `focus` is `src/lib.rs`.
- Each example `runtime.toml` MUST explicitly contain `[runtime.control]`,
  `[runtime.retain]`, `[runtime.watchdog]`, and `[runtime.fault]`.
- Each example MUST declare a `CONFIGURATION` and bind a program instance to a
  task using `PROGRAM <instance> WITH <task>`.
- Example fixtures MUST NOT contain populated authentication tokens,
  passwords, secrets, private keys, or API keys. The one exception is an HMI
  example's demo users (`hmi_equipment`, `hmi_tank_level`, `room_heating`):
  their stored password hashes verify passwords equal to the user names, which
  the example's README gives together with `trust-runtime hmi-password` to
  replace them before real use. No example commits a token, the mesh's
  included (specification 11, 6.8.0a).

### 3.3 PLCopen Motion starter

- The motion starter MUST use a project-relative vendored
  `PLCopenMotionSingleAxis` dependency at version `0.1.0`, include that
  library's manifest, demonstrate `MC_MoveAbsolute`, and expose motion proof
  values.
- The starter MUST be portable outside the repository and MUST NOT depend on an
  unnecessary `Globals.st`.

### 3.4 VSIX and acceptance evidence

- Every Unix and Windows release VSIX MUST bundle `trust-lsp`, `trust-debug`,
  `trust-runtime`, and `trust-dev` under `editors/vscode/bin`; Windows artifacts
  use `.exe`. The bundled `trust-runtime` and `trust-dev` MUST come from the
  same target and release build so native Testing cannot fall back to a stale
  workbench binary from `PATH`.
- The acceptance-journey batch MUST remove helper-produced PNG files,
  including diagnostic `runner-output` copies, before validating the retained
  evidence tree.

### 3.5 Example READMEs

Every example teaches one thing, step by step (owner, 30 October 2026). The
`README.md` of an example has these sections, in this order:

1. The title, then one or two sentences: what you do and what it teaches.
2. `## What you learn`: two to four points.
3. `## What you need`: truST in VS Code, any hardware, and how long it takes.
4. `## Step by step`: numbered steps. Each step says what to do, with the exact
   name of the command, button or field, and what you see, with the values of
   a real run of the packaged extension.
5. `## What happened`: the idea behind the result, as a definition, then in
   words, then its formula with every symbol named where it has one, then
   worked with the numbers of the run.
6. `## Try it yourself`: changes to try, each with what to expect.
7. `## Reference`: the files, the signals and their addresses, and how to adapt
   the example. A control example also states what the control platform
   purpose §3 requires: the plant assumptions, the applicability limits and
   the validation needed before use on another plant.

The control course lessons follow their own template
(`docs/specs/control-course-lesson-template.md`). A folder README that only
lists the examples beneath it is an index: its title, one or two sentences,
and a table of its examples with what each teaches.

A walkthrough's values come from a run of the packaged extension by a journey
of the acceptance harness, so a README cannot drift from the product. The check
`scripts/check_example_readmes.py`, which CI runs, requires the sections in
this order in every README under `examples/` except the catalog
(`examples/README.md`), the course, the archive and the listed indexes. Its
pending list names the READMEs not yet converted and may only shrink: a listed
README that passes fails the check until it is taken off the list.

## 4. Live Values

### 4.1 Ownership, placement, and capability

- Live Values owns runtime values, I/O, globals/memory, controlled Write,
  Force, Release, `Release all forces`, and operation feedback. It MUST NOT
  render Start, Stop, Connect, Disconnect, Local/External target selection,
  embedded compile diagnostics, pause/step controls, or another lifecycle
  selector.
- Opening Live Values from Devices & Connections MUST reuse the active editor
  group. Other launch routes use column two.
- Simulator I/O supports read, Write, Force, and Release. Attached managed or
  remote I/O supports those operations when reported capability and
  authorization allow them; a blanket remote-only disable gate is forbidden.
- Runtime status MUST propagate role-derived write, force, and release
  capabilities to the active session. Controls MUST disable before click with
  a visible reason when denied. A forced row MUST require Release before Write.
- What a row may do follows its section and its state: `live`, `forced` (a
  forced row is released, never written or forced again) or `readOnly` (an ADS
  tag added without writes is neither written nor forced). Each operation that
  is not allowed carries its reason, the row's state first, then its section,
  then the session's access. When the runtime reports no access, everything is
  allowed in simulate mode and nothing in online mode, with
  `Write/force permissions are unknown — reconnect with an engineer token.`
  while a session is attached or running, else
  `Connect with an engineer token to write or force.` (§6.9).
- Write, Force, and Release MUST use the attach-safe I/O request path for
  remote sessions.
- Without a debug session, Live Values reads and writes the runtime that the
  window is connected to (§6.1) over that connection, with the token that
  Connect authenticated with, as CODESYS and TwinCAT offer Write Values and
  Force Values after Login without a debugger (`liveIo` and `liveIoAct`,
  §6.9). Its target is the runtime that the settings name online, at their
  endpoint or, when they name none, at the project's own runtime's; another
  runtime is never read over the window's connection. While the panel is
  visible it asks `io.read` every 250 ms, one request at a time, and shows the
  scan as a session's (§4.3). Write, Force and Release send `io.write`,
  `io.force` and `io.unforce` for a direct address and `set`, `var.force` and
  `var.unforce` for a global's row (specification 11 §6.8.1), once each; a
  Write or a Force needs a value. The runtime decides by the token's role
  (specification 11 §6.9.5): the I/O requests need no debugging, a global's
  need the runtime's debug surface, and a refusal is the operation's error
  with the runtime's words. The runtime status asks the target with the same
  token, so the rows follow the role the writes are sent with, and says
  `windowConnection`; the header then reads `Connected`. A read that gets no
  answer is `connection_lost` and a refused read `request_failed` (§4.4).

### 4.2 Force safety and mutation feedback

- A simulator Force is one deliberate action. A connected managed or remote
  target requires an explicit first `Arm force` action; the second action may
  pin the value. The panel MUST explain this policy.
- Arming feedback remains in the sticky header, uses the shared quiet warning
  treatment rather than a filled action color, and remains explicit after a
  release.
- Every forced row MUST display a visible `FORCED` badge. The header MUST expose
  an accessible, pressed-state `Forced (N)` filter that shows only forced rows
  and suppresses empty groups.
- Row actions MUST spell out `Write`, `Force`, and `Release`; `W`, `R`, `F`,
  and `F*` abbreviations are forbidden.
- Program-driven outputs or memory that cannot be written MUST explain that
  Write is disabled and that Force is the override path when Force is
  available.
- When forces exist, `Release all forces` MUST be visible. The webview sends
  the forced addresses and the host processes the listed releases.
- Write, Force, Release, and Release-all feedback MUST remain visible in the
  sticky header. Failure uses error treatment; permission, armed force, and
  active-force state use warning treatment. Only bounded transient startup,
  unavailable, or success feedback may expire automatically.
- The host says how long each message stays and what it reports, from where
  the message comes, and the panel acts on that, never on a message's words:
  a message of the unavailable route (§4.4) stays until live values arrive;
  success feedback, a write queued or a force released, expires; a failed
  Force says so, which clears the panel's pending Boolean forces; and a
  release says so, which adds `Force remains armed for this target.` while
  the target stays armed.
- Each message's treatment comes from its source the same way. The host gives
  error treatment to every failure it reports, a Start or Stop that failed
  among them, except a runtime that keeps debugging disabled, whose message is
  guidance; warning treatment to a Force that made a value active; and success
  treatment to a write queued and a force released. The panel gives warning
  treatment to its own armed-force feedback, its active-force summary and the
  runtime's access reason. The active-force summary replaces any message but an
  error or an access reason, and goes when no force remains. Guidance,
  including the unavailable route's, is plain.
- Successful row operations use the prefixes `I/O write queued for`,
  `I/O force active at`, and `I/O force released at`. Success feedback expires
  after exactly 5000 milliseconds only if it is still the current message.
  Standing active-force feedback MUST NOT auto-expire or be cleared by an
  ordinary value refresh.
- A mutation captures the preceding scan number and refreshes visible rows
  only after a newer runtime scan is observed.

### 4.3 Table and value presentation

- The debug adapter writes each entry as the table shows it: `TRUE` or `FALSE`
  for a truth value, the decimal digits of a number of any integer type
  (`USINT` included), the value type in capitals; an entry without an address
  or a value is left out, and the globals that an ADS tag binds form their own
  group (trust-debug `adapter/io_values.rs`).
- The value type is the runtime's; when the runtime names none, the debug
  adapter names the type that the entry's direct address names by its size
  (IEC 61131-3 §6.5.5, Table 16: `X` or no size prefix `BOOL`, `B` `BYTE`, `W`
  `WORD`, `D` `DWORD`, `L` `LWORD`). The table shows that type and infers none.
  `Type` and `State` are visible columns, state uses badges, and source
  provenance is muted context beneath the name rather than another column.
- BOOL rows use a compact TRUE/FALSE chooser for Write and Force. A forced BOOL
  row shows Release, hides the editable value, and explains that release is
  required before Write. Row controls remain aligned.
- A numeric row's write box starts empty: the operator types the value to write
  or force, as the prepared value of a CODESYS or TwinCAT watch list, and the
  current value stays in the Value column. Write or Force with an empty box
  sends nothing and asks for a value.
- The header identifies the selected target, current scan, and DEC/HEX/BIN
  format. The table identifies `Name`, `Value`, `Type`, `State`, and `Actions`.
- The target label is the runtime's name of §5.1, `Simulator` for the built-in
  simulator; without a name, `Connected runtime`, `Runtime at <endpoint>`, and
  `Local runtime (control socket)`. Scan labels
  use `scan #N`, and accessible context states
  `Rows are from runtime scan #N`.
- BYTE, WORD, and DWORD values use uppercase IEC-style `16#…` and padded
  `2#…` forms in hexadecimal and binary modes.
- Safety verbs MUST not wrap. Row actions are quiet secondary controls, not
  repeated filled-primary buttons, and the action column reserves stable
  width and spacing.
- The shared row grid reserves actions with `minmax(160px, max-content)`, a
  6-pixel column gap, and compact control widths of 46 and 62 pixels.
- Narrow panes retain identifiable columns with horizontal scrolling. Long
  names ellipsize without collapsing adjacent columns, expose the full name
  and address as accessible context, and allow source provenance to wrap.
- The five columns use minimum tracks of 116, 52, 38, 64, and 160 pixels for
  Name, Value, Type, State, and Actions respectively.
- Active and compatibility Live Values surfaces consume shared `--trust-*`
  roles and MUST NOT define or consume a private Live Values token layer.

### 4.4 Session truth

- No-session, stopped, disconnected, terminated, and cancelled-I/O paths MUST
  clear stale values through one unavailable-state route.
- A simulator with no session tells the user to Start. A selected unattached
  remote tells the user to Connect. Raw adapter no-session errors are
  normalized to those product states. The language server words them
  (`trust-lsp.runTargets`, action `unavailable`, §6.9) from the lifecycle
  snapshot: an online runtime that the lifecycle does not name connected gets
  `Connect to the selected runtime to see live values.`, or, when that runtime
  answered Connect but keeps debugging disabled (§5.1), that reason and the
  state `Debugging disabled`; a runtime that the controller bar is connected
  to (§6.1) needs no session, since Live Values reads it over that connection
  without debugging (§4.1), and gets `Waiting for the connected runtime's
  values.` until its values arrive, also when it keeps debugging disabled;
  every other target, the Simulator among them, gets `Start the runtime to see
  live values.`
- The language server reads a failed I/O state request of Live Values
  (`trust-lsp.runTargets`, action `failure` with `request: "ioState"`, §6.9)
  as one of three kinds, and the panel acts on the kind:
  - `no_session`, `No active Structured Text debug session.`: there is no
    session to ask, or the session is gone. VS Code says
    `No debugger available`, `Can not send 'stIoState'`, or `Canceled` (one
    `l`) for the requests of a session that ends; the debug adapter says
    `no program runs: launch or attach first`. Live Values takes the
    unavailable route with the guidance above; a Start whose first request
    fails so, and Devices & Connections, show the message.
  - `connection_lost`: the connection under the request failed: its text
    names a connection, a socket, `ECONNRESET`, `ECONNREFUSED` or `EPIPE`, a
    timeout, or something `cancelled`, `closed`, `terminated`, `not connected`
    or `disconnected`. Live Values takes the unavailable route with
    `Live Values lost connection to the runtime. Restart or reconnect the
    runtime, then retry.`
  - `request_failed`: any other failure, `I/O state request failed: <its
    text>`, shown as the panel's status; the rows stay.
- An attached session is `Connected`; its endpoint comes from the debug
  session. A reachable online target without an attached session is
  `Not connected`, not `Running`, unless the window is connected to it, when
  it is `Connected` (§4.1), also when that runtime keeps debugging disabled,
  since Live Values reads it without debugging. An online runtime that the
  window is not connected to, which answered Connect but keeps debugging
  disabled, is `Debugging disabled` in Live Values, not `Not connected`.
- The lifecycle pill contains only lifecycle state and MUST NOT append ADS or
  other protocol commentary.
- Ending Debug drops the debugger's values and reads the selected controller
  through its window connection. Changing editor focus does not change the
  target. A debug session for another PLC cannot supply the connected
  controller's values or receive its writes, forces or releases. Ignore
  delayed I/O events from the previous session. After reconnecting, even to
  the same address, the Live Values header and rows MUST reflect the current
  connection. A delayed status, failure or repeated disconnect notice from
  an earlier view MUST NOT clear those rows or change the current header.
  Losing the connection clears stale values, capabilities, operation
  banners and Connected state. A status message
  changes the runtime header only when the host says the session was lost
  without a runtime status to send, as when the active debug session becomes
  one that is not Structured Text; the header then shows the target it last
  showed, without a connection or capabilities, and invents no mode or
  endpoint. Every other header comes from a runtime status. Termination handling
  MUST NOT immediately restore stale state from an older lifecycle snapshot.
- Structured Text Stop MUST track the relevant ST session even when VS Code has
  no active session, await its termination event, and wait the bounded UI
  settle interval before resolving.
- The contributed and dynamically provided debugger configurations MUST both
  expose `truST Simulator`.
- Live Values prefers the selected runtime's friendly label. Managed Start,
  lifecycle attach, sidebar Connect, and canvas Connect propagate that label;
  raw endpoint text is fallback only.
- Live Values subscribes to the shared lifecycle model for status but MUST NOT
  request another I/O snapshot for every lifecycle event.

## 5. Devices & Connections

### 5.1 Panel, target, and lifecycle

- Panel and HTML titles MUST be `Devices & Connections`; `Network Canvas` is
  permitted only as an internal identifier and MUST NOT appear in the built
  webview or runtime-rendered strings.
- Lifecycle ownership is exact: Simulator and managed-local targets use
  Start/Stop because the extension owns their processes; unowned remote targets
  use Connect/Disconnect because the extension owns only their sessions. Every
  runtime reports in its `status` what `shutdown` does to it, as
  `program_control`: `keeps_control` when it still answers after `shutdown`
  and `restart` starts its program again (specification 34 STATE-08), and
  `process` for a legacy runtime whose `shutdown` ends its process.
  A runtime that does not report the
  field counts as `process`. This is a lifecycle fact of every runtime, not a
  board flag. A runtime that the extension does not launch and that reports
  `keeps_control` also offers its program's `Start` (or `Resume`) and `Stop`,
  decided by the controller bar's rules of §6.1, so that the panel and the bar
  never disagree. For a stopped program the panel reads `program.active`
  with the endpoint's credential (specification 34 §11.2). An empty store
  (`active: null`) disables Start with the same Download guidance as the
  bar. An unsuccessful lookup follows the rule in §6.1. When enabled,
  Start sends `restart`. When the program is paused without
  a debugger hold, Resume takes Start's place and sends `resume`. While the
  program runs, is paused or is faulted, Stop sends `shutdown` after the
  confirmation of §6.1. The panel shows both controls in every state and
  gives the bar's reason for each disabled control. Before sending, the
  panel reads `status` again and, for Start, rechecks the installed program.
  If the reported `runtime_id`, state, debugger hold or installed program
  changed since the panel showed it, the panel sends nothing and says so.
  It sends the
  request once: a lost answer is followed by a reading of the state, never by
  the request again, and one request to a runtime runs at a time, from the
  panel or the bar (§6.1). Start sends the mode
  `warm`: the RETAIN variables keep the values they had when the program
  stopped and every other variable takes its initial value (IEC 61131-3 Ed.3
  §6.5.6.1), as a power cycle starts a project that keeps retained values
  (specification 34 STATE-08). Stop and Start therefore act on the variables as
  a power cycle does, as on an S7-1500, which "always starts up in a warm
  restart" and initializes its non-retentive tags (Siemens, S7-1500 manual
  collection, "Startup mode",
  https://docs.tia.siemens.cloud/r/simatic_s7_1500_et_200mp_manual_collection_itit_20/basic-information/automation-system/commissioning/operating-modes/startup-mode).
  A cold start, which also gives the RETAIN variables their initial values,
  is the side panel's `Cold Restart` (§6.1) and `trust-runtime ctl restart
  cold`. Rust chooses the mode, never the extension. Start and Resume need the
  Operator role and Stop the Admin role, as the runtime's operation registry
  states (specification 11); below that role the action stays visible but
  disabled, and its reason names the role needed and the role of the
  connection. A `process` runtime
  keeps the rules above: one on another computer is never stopped from the
  panel, because nothing in the panel could start it again, and the Simulator
  and managed-local runtimes use their launchers.
  Transitional lifecycle state disables the primary action. A remote is
  unreachable only when its probe in that refresh failed; an unreachable or
  endpoint-less remote keeps Connect visible but disabled with a recovery
  reason. A remote that no probe asked in that refresh (its endpoint switched
  off, the simulate mode, or a session running) is `Not connected` with Connect
  enabled, since Connect probes it first. A managed runtime whose status is unavailable keeps Start visible but
  disabled and MUST NOT be represented as stopped. The project's runtime and a
  managed runtime that have not answered before the panel's gather deadline
  are `Status unavailable` for that round, never unreachable or stopped; another
  configured runtime is drawn again from its next answer.
- Names are unique in Devices & Connections, as device names are in TIA Portal
  and CODESYS. `Add a runtime` refuses a name that a runtime of the panel has,
  whatever the case of its letters, at the field: `A runtime named "<name>" is
  already in Devices & Connections. Choose another name.` `Connect existing
  runtime` has the field `Runtime name (optional)`, with the help `This name
  appears in the Target list for this workspace.`; a name typed there, trimmed,
  is saved for the workspace by the runtime's normalized control endpoint and
  replaces only that endpoint's earlier name, and a blank name saves nothing and
  removes nothing (owner, 14 December 2026: the names come from Devices &
  Connections). A runtime that the extension does not launch has that saved
  name, in the Target picker and on the bar, while Devices & Connections is
  closed and after VS Code restarts, else the name that Devices & Connections
  gives it, else the name that the extension gave it at Connect, else its host
  and port. A configured runtime at the endpoint of the project's own runtime is
  that runtime's one entry. Two runtimes that report one name, on
  different computers, are each followed by where they run, in the panel and in
  the picker: `Line 3 (192.168.0.10:18080)`, the host and port of a TCP
  endpoint, else `this computer`; a socket path is never shown. A project can
  have several runtimes, so every runtime is listed by its own name, never by
  its relation to the project (owner, 14 December 2026). The project's own
  runtime has the name that Devices & Connections gives its endpoint, else the
  resource name of the project's `runtime.toml` (`[resource] name`), else the
  project folder's name; a resource called `Simulator`, the built-in target's
  name, is named by its folder. Live Values reports that name with its status
  (`liveValues`' `projectLabel`), and two targets of one name, the project's
  runtime among them, are each followed by where they run, the project's by
  its own endpoint.
- An invalid saved selection falls back to Simulator. Remote labels retain the
  endpoint port so same-host targets remain distinguishable. Lifecycle success
  requires the requested terminal state (`running` after Start, `stopped` after
  Stop); `starting`, `stopping`, missing, and unknown states are not success.
  Stopping a managed runtime ends the extension's attached session when that
  session is online and connected to the stopped runtime, known by its control
  endpoint (surrounding spaces aside) or by its name; a blank endpoint or name
  matches nothing, and a session with another runtime or the simulator stays.
  The language server decides it (`trust-lsp.runTargets` action
  `managedStopEndsSession`).
- Before React mounts or topology resolves, the webview MUST synchronously
  paint a themed loading shell saying `Loading your devices...` and
  `Reading the project's runtime and connections.` Refresh starts
  asynchronously. Any acceptance-only delay is explicit and capped at ten
  seconds.
- The sidebar and graph share one selected-runtime store. Workspace state is
  primary; workspace-keyed global state and an extension-global-storage file
  are durable fallbacks across real VS Code restart. Re-selecting an existing
  ID repairs missing fallback copies.
- Successful Connect also selects the runtime. `Set as run target` selects
  without connecting: the simulator as `simulator`, a managed runtime by its
  name, and another runtime by its control endpoint; a runtime without a
  control endpoint cannot be selected and says why.
- Connect changes nothing until it succeeds. It probes the runtime's control
  endpoint and requests `status` with the token stored for that endpoint; it
  succeeds when the controller authenticates and answers. The sidebar and
  the active Devices & Connections inspector use the same Rust controller
  session (§6.1). Rust checks that the selection at the start of authentication
  still matches the window before accepting the connection. A stale reply
  leaves the current connection and settings alone. The extension forwards
  the two selections and applies only the effects Rust returns.
  When Connect changes targets, authenticate first and then end the
  previous target's Simulator launch or attached debugger by its exact
  session ID, as for a change in the Target picker. The previous external
  PLC program keeps its state. Publish the new connection and settings only
  after the session ends and Rust rechecks the selection. If termination
  fails or a replacement session appears, leave the new target disconnected.
  An unrelated session never substitutes for the previous one.
  Connect never attaches a debugger. The runtime can report
  debugging disabled and still provide program control and Live Values.
  Only a successful Connect points the runtime
  settings at the runtime and selects it. A failed Connect (runtime not
  reachable, missing or rejected token or failed status request)
  leaves the previous target, runtime settings and status bar as they were.
- Connect in online mode with an empty `runtime.controlEndpoint` connects to the
  workspace project's own runtime, whose endpoint and token `trust-runtime ctl
  --project <dir> endpoint --json` reports at each attempt (specification 11
  §6.8.0a), and uses that token. Its successful Connect leaves
  `runtime.controlEndpoint` empty, so the next attempt asks again and follows a
  runtime that restarted on another port. A runtime that this command reports as
  not running fails the Connect with the command's message.
- The Target picker offers the workspace project's own runtime, by its own name
  (above), while it runs outside VS Code, for example started from the command
  line: `trust-runtime ctl --project <dir> endpoint --json` reports its endpoint
  (specification 11 §6.8.0a), and it answers there. Selecting it puts the runtime
  settings online with an empty `runtime.controlEndpoint`, so that each connection
  asks for the endpoint again and follows
  the runtime when it restarts on another port. It is a runtime the extension
  connects to. Once connected, its program controls follow `program_control`
  just like any other external runtime. It stays in the list
  while it is selected; when its runtime does not answer, its status says that it
  is not running and Connect is disabled with that reason. It is that runtime's
  only entry: being online with the project's endpoint adds no second one, and a
  Connect to that endpoint, also from Devices & Connections, selects this entry,
  so the sidebar Target, its Target picker and the status bar give it one name
  (the owner, 29 October 2026): its own (owner, 14 December 2026). While it does
  not answer, Connect's reason reads `The selected runtime is not running.`
- After a successful Connect the sidebar Target, its Target picker and the
  status bar name that runtime, also when it is not a configured additional
  endpoint. Its node in the graph offers Disconnect and `Set as run target`
  for that endpoint: a runtime does not know the address it was reached at, so
  the graph gives its live node the endpoint that answered. `Set as run target`
  on a remote node without a control endpoint selects nothing and says why; it
  never selects the Simulator.
- A failed Connect keeps the runtime's node in the graph and shows the failure
  on that node. After a missing or rejected token the node's primary control
  stores a token for that endpoint, and Connect stays available on the node as
  the retry.
- The language server names a failed Connect's remedy (`trust-lsp.runTargets`,
  action `connect`): `openDevices` when the runtime accepts no connection or
  its `status` request gets no answer, `setAuthToken` when the runtime refuses
  a missing or rejected token by its code, and none for any other failure. The
  sidebar's notice of the failure offers `Open Devices & Connections` for the
  first, saying that the runtime is not reachable, and `Set auth token` for the
  second. The extension never reads the failure's text to choose.
- A runtime that answers Connect but reports debugging disabled becomes the
  selected target without an attach session. The sidebar's controller bar
  shows its state with Disconnect, and Debug disabled with the reason
  `Debugging is disabled on this runtime.`, which its attention line repeats
  (§6.1); the status bar shows its state (§6.9). Live Values reads it over the
  window's connection, which needs no debugging, and shows its values with the
  state `Connected` (§4.1). The graph's issue says that debugging is disabled
  on that runtime and names `debug_enabled` under `[runtime.control]` in its
  `runtime.toml`, and it does not direct the user to Devices & Connections.
  Both entry points show the same capability notice while connected.
  Disconnect or loss of the controller clears it. Live Values then offers
  Connect (§4.4).
- Selecting a run target, in the sidebar Target or with `Set as run target`,
  makes it the target that Start, the status bar, Live Values and HMI Live act
  on. A session with another target ends first. For an external controller
  this releases the window's connection even when no debugger is attached.
  Returning to that target requires Connect again. The program keeps its
  state. The extension also clears failures for the old target. The runtime settings
  then name the selected runtime's control endpoint in online mode, or leave
  online mode for a target without one (the Simulator, a stopped managed
  runtime). Selecting opens no session. When the previous session does not end,
  the selection stays as it was and a warning says why.
- A managed local runtime and its stored control address are one Target
  entry. Selecting its address resolves to the same managed runtime, including
  its lifecycle and project. A stopped managed runtime retains its name.
  If the project on disk is shown separately from a managed runtime, it
  cannot inherit the managed endpoint or state, even while that runtime is
  stopped. A discovery-only host shows `Discovered` until reached directly.
- The lifecycle helper for ending a debug session (`trust-lsp.runTargets`,
  action `stop`) is separate from the controller bar's program Stop and
  Disconnect (§6.1). When no debug session exists it leaves an online runtime
  by turning the control endpoint off
  (`runtime.controlEndpointEnabled` false, `Runtime endpoint disabled.`); with
  no runtime connected it changes nothing and succeeds (`Runtime already
  stopped.`).
- Managed Start/Stop uses fleet lifecycle. Successful managed Start attaches
  through the shared helper with the reached endpoint and friendly label,
  selects the target, and makes Live Values usable. A static fake local-runtime
  capability flag is forbidden.
- Runtime-node controls retain the same ownership rules. They offer
  `Set as run target` and Settings, offer Logs only when a log backend exists,
  and make credential recovery primary after an authentication failure without
  inventing remote process ownership. Their placement in the inspector is
  §5.12.

### 5.2 Setup tasks and stable panes

**Add a host before its runtime** (owner, 19 December 2026, Devices & Connections).

- One primary action, `Search for devices`, starts discovery in a click (§2).
  Show the results **on the canvas automatically** as temporary cards, clearly
  separated from saved equipment. Keep the existing layout and connections
  visible. Each card names the device, its address or port, and how it was
  found. Show the real transport where known (USB, Ethernet, Wi-Fi), or
  Network when the medium is unknown. Show all discovered protocols together.
  A computer can have a USB network connection. If its runtime is also
  discovered, keep the computer’s name on the card and identify the runtime
  separately. A serial port alone proves
  neither a running controller nor communication. Never invent a link.
- The user chooses which discoveries to keep. A computer offers `Add host`,
  a runtime or USB serial port opens confirmation with its endpoint filled in,
  and a service opens the appropriate connection form for its explicit owner.
  Mark existing items, allow discovery to be dismissed and repeated, and
  remove merged duplicates. Searching, dismissing and cancelling do not write
  to a project, open a serial port, install software or create any targets.
  Preserve advanced search by origin and the explicit fieldbus confirmations
  of §2. `Edit` also allows adding a computer by address without discovery.
- Choosing `Add host` adds that computer to this workspace as a separate host
  beside `This computer`, even with zero runtimes. Searching or cancelling adds
  nothing. Adding a host neither signs in nor installs software. It creates no
  runtime, control endpoint, target, link or evidence of connectivity. Keep the
  host across refresh and reopening. Repeating the addition does not duplicate it.
- **Existing runtimes appear automatically** (owner correction, 19 December
  2026). Opening the canvas, returning to it and refreshing its inventory show
  each computer with all its existing programs, including stopped managed
  runtimes, configured controllers and runtime reports. A computer can have
  zero, one or many children. Include runtime announcements automatically
  without requiring Edit, a manual search, a saved target or opening a port.
  Show announced runtimes as discovered until verified. Reconcile them with
  known programs by stable identity or unambiguous endpoint (§5.6).
  Displaying an announcement never saves a device, signs in, opens a control
  session or claims a working link. The operator chooses what to keep.
- **Manual additions use empty slots**. Normal view shows the equipment
  and connections. Keep setup controls and placeholders out of computer
  headers. There is no permanent Add runtime or Connect existing runtime
  button. In Edit, restore the empty dashed slot with a plus beside a
  computer's existing runtimes or in the first position of an empty host.
  Use the same visual treatment at the workspace, connection and signal
  positions (§5.14). The plus is the action. Its accessible name and tooltip
  identify the position. Done hides the slots without changing the inventory.
- On this computer the runtime slot opens local creation, names its
  destination and explains how to start the created runtime. On an added
  computer the slot opens the menu for that computer only. Never direct
  local creation to a chip or remote host.
  An explicitly managed runtime uses the name in the local fleet even when
  its stopped control address also appears in the workspace. Its stopped
  state offers Start without a connection warning. Start from the canvas
  or controller bar prepares the same toolchain as the simulator (§5.10,
  specification 44 §4.6) before launching the managed program.
- If a runtime does not advertise an address, its operator can still enter
  an address or choose a USB port from the appropriate Edit slot.
  Listing ports only reads the local device inventory. It must not open a
  port or imply that a controller runs there. Choosing a port fills the
  address. Only the user's confirmation adds the endpoint.
- An inspector identifies the owner of the selected connection and keeps
  the selected item legible. Make the distinction between an active link
  and a configured link clear without relying on colour. The canvas labels
  the control routes separately from Mesh and other program traffic.
- Show how this computer reaches other hosts. Draw a labelled control
  connection between the local frame and the appropriate remote frame for
  the runtime control addresses used by the editor. Show the transport
  (for example USB serial, TCP or TLS) and whether the runtime answered.
  Distinguish forwarded addresses assigned to another computer. If several
  runtimes share a route, show partial availability when only some answer.
  A saved SSH address alone supplies no control connection. Keep a known
  failed route visibly distinct from an answering one. Do not infer a
  physical medium from an IP address. Keep these connections distinct
  from program traffic, mesh membership, cloud policies and field wiring.
  The ends, transport and state must be understandable without hovering,
  opening an inspector or consulting a manual. This applies in both modes.
- On an added computer, installing
  from that host uses its own SSH address and port and asks for sign-in and
  the runtime name there. Never ask the user to select the computer again,
  silently target another computer, or offer a local process as a remote install.
  A cancellation or failure leaves the added host available for another attempt.
  The standalone commands below still work.
  The saved computer’s Edit slot offers `Connect existing runtime`. The
  runtime address can be a forwarded control endpoint. Its explicit association
  with this host takes precedence over guessing from its address.
- The installed runtime joins the host on which the operation began. A second
  runtime on the same host is a separate child. Retain the host's identity,
  including when the runtime reports its own topology. Distinguish computers
  by address and reported identity, never by display name alone. An ambiguous
  match cannot move a runtime. Preserve chip, local, managed and previously
  configured runtimes, their states, and the owners and ends of every connection
  (§§5.5–5.6). The host name, address, runtime membership, and connection
  endpoints must be legible together. Show only links supported by evidence.
- The canvas must represent every supported kind of hardware, runtime and
  simulator, every available communication protocol and I/O driver (including
  GPIO), and the mesh and cloud systems and relationships that the runtime
  reports. Use the protocol names in specification 42 §2 for driver and
  program links. Distinguish the reported EtherNet/IP cyclic and message
  links (specification 50), Siemens S7 (51) and MQTT with Sparkplug B (32).
  Preserve the reported kind, owner, identity, status and connections
  for hardware the editor has no special illustration for. Show unavailable or
  unknown status honestly. A rendered example does not prove a live connection.
- Rust validates and reconciles workspace host identities, installation targets
  and membership. Keep credentials out of the host list. The webview displays
  the result and forwards the selected identity.

- Manual setup uses the contextual actions in §5.14, including installing
  truST on a chip from the supported chip files (§5.12).
- **Install over SSH** (specification 34 TARGET-11; owner, 16 December 2026:
  "We need sidebar and ssh in the release"). The commands
  `truST: Install truST on a Computer over SSH…`,
  `truST: Update truST on a Computer over SSH…` and
  `truST: Remove truST from a Computer over SSH…` run
  `trust-runtime computer install|update|remove --json` and show what its JSON
  lines say, in VS Code's own dialogs; they decide nothing themselves.
  - The computer is chosen in a quick pick that lists the computers that
    `trust-runtime discover --only computer --json` finds, as they are found:
    each with its name, its address and its SSH server's identification line,
    and `Enter an address…`, which asks for the computer's
    address, with `:<port>` when SSH listens on another port than 22. A command
    given a computer (`{"ssh": "<address>:<port>"}`, the `params` of a computer
    find) asks no quick pick. On the canvas show named computers before the
    manual entry, with a clear message when the search is still running or empty.
  - Then the user name on that computer, proposing the one used last, and for an
    install the runtime's name, where an empty answer keeps the command's
    default. Dismissing any of them ends the command before it starts.
  - The operation shows a progress notification whose message is the `text` of
    the step that started, and the share of a `package` or `send` step that is
    done. It cannot be cancelled while it runs, because a stopped install would
    leave the computer half changed; its questions can be refused. A new host
    key is confirmed in a modal dialog that shows the question's `text`, with
    `Trust and sign in`; a password is asked in a masked input box whose prompt
    is the question's `text`. Dismissing either refuses, and the computer stays
    as it was.
  - An install's token goes to SecretStorage for its endpoint, as a typed
    connect token does, and the endpoint joins the fleet by Rust's `add_host`
    rule, which keeps a `tls://` endpoint as typed. VS Code reaches the runtime
    at once, because the install recorded its certificate in truST's known
    runtimes (specification 11, 6.8.0b). The end shows the result's `text`
    with `Show in Devices & Connections`. An update shows its `text`. A removal
    first asks in a modal dialog whether the computer's projects go too
    (`Remove truST` or `Remove truST and its projects`) and ends with its
    `text`. A failure shows its `error` (17 December 2026, G758).
- The workspace slot opens the device menu. A host slot adds a runtime
  there. A runtime slot adds a connection there. The empty cells sit beside
  their siblings in the body of the corresponding frame, clear of the
  header, links and each other. Keep these positions in dense layouts too.
- Setup uses shared inspector, header, section, button and help roles. The
  workspace menu is labelled `Workspace`. A chip install requires a supported
  USB target, release firmware folder and explicit confirmation naming the
  chip and port. The installer verifies the chip before programming it
  (specification 34 TARGET-04). A search never starts installation.
- Connect-existing uses shared chrome, password-masked optional token input,
  plain `Runtime address` guidance, a search hint, and `Connect runtime`. Host:port normalizes to a control endpoint; a `tcp://`,
  `tls://` or `unix://` endpoint is kept as typed. A `serial://` endpoint
  follows the runtime client's serial port rules (specification 11 §6.8.1).
  Requests on one serial line must not interleave. Invalid input
  is refused with the address help and is not added to the fleet
  (26 October 2026; the canvas used to add such text as an endpoint). An
  endpoint already in the fleet is not added twice. A runtime that the canvas
  creates joins the fleet by the same rule: Rust's `add_host` answers the
  fleet's endpoints with the new runtime's control endpoint.
- Connect tokens go to SecretStorage; probes read them from there; settings
  resolve against the active workspace. Legacy plaintext writes and
  result-obscuring global success toasts are forbidden.
- Endpoint edit breadcrumbs read
  `Devices & Connections / Edit <user-facing protocol>`, not raw role badges.
- Async refresh snapshots the current panel before awaiting, aborts when that
  panel was disposed/replaced, and posts only through the stable snapshot.
- Backend health, mode, state, detail, and schema identifiers MUST be
  translated to product labels. `configured_policy` renders `Configured`;
  lifecycle appears in one title-case `State` row. Schema summaries translate
  relevant fields to `Connection file`, `Polling`, and `Enabled`.
- Opening a new drawer or choosing a new protocol clears stale apply,
  validation, and fault results in host and webview.
- EtherCAT Browse remains a channel picker labelled `Add channels`, sends a
  dedicated add-EtherCAT-channels message, and persists `selected_channels`
  through `comm.apply`; it MUST NOT enter ADS tag import.

### 5.3 Canvas and endpoint lifecycle

- React Flow controls and summaries use shared low-prominence chrome.
  Protocol, topology role, disabled state, draft state, and grid lines use
  shared semantic roles. Draft topology has a distinct `DRAFT` marker and
  label knockouts that keep edges out of text.
- The graph reframes after structural topology changes, child endpoint
  appearance, selection/focus changes, drawer-width changes, window focus/
  resize/visibility changes, or detection of off-screen rendered nodes.
- Edit/setup slots hide while a right-side drawer is open. Connect-existing
  and Adopt success return to a clean graph without edit placeholders. The
  webview content MUST NOT repeat the `Devices & Connections` page title that
  is already present in the VS Code tab.
- Empty equipment guides the user to `Search for devices` or to the
  applicable `+` in Edit. There is no global Add action.
- Endpoint removal is a two-step action with explanatory confirmation and
  Cancel.
- Identical topology or schema refreshes MUST NOT erase an in-progress edit.
  Reset decisions compare stable content signatures.
- Endpoint Disable/Enable is shown only when supported by backend schema,
  remains visible in the graph, and writes through offline `comm.apply`.
  `Enable` writes the form's values and turns the connection back on: a
  `comm.apply` upsert of its instance, since an edit keeps a disabled instance
  disabled (specification 11, communication apply mutation).

### 5.4 Add, edit, browse, and recovery

- Add, edit, node-summary, and protocol panes use shared inspector, section,
  field, input, button, and message chrome.
- The `Add connection` picker shows the applicable groups `Devices and I/O`,
  `Read tags from another PLC or server`, `Share truST values`,
  `Send and receive messages`, `Simulation`, and `Advanced integrations`.
- Schema `json_array` fields use list editors and serialize to arrays. Boolean
  fields use On/Off checkboxes, acronyms retain capitalization, exposed
  globals use product language, and secret help states saved secrets are not
  shown.
- Browse access labels spell out `read/write` and `read-only`.
- Inside forms, Add/write actions remain visible but neutral-disabled when
  there is no valid selection or a browse/route error blocks the operation.
- ADS route recovery stays inline in Browse, offers `Create route`, and
  explains TwinCAT administrator/manual PowerShell requirements without
  referring to the retired ADS panel. `Create route` creates the route (owner,
  16 October 2026), as TwinCAT's own Add Route does: it asks once for the
  TwinCAT computer's administrator login and sends it only to the guarded
  `ads.route_add` operation of specification 11, which never stores or echoes
  it; then Browse retries. The generated PowerShell route stays available as
  the alternative.
- OPC UA authentication failures offer `Edit credentials` and reopen the form
  with the failed target prefilled.
- ADS and OPC UA browse each receive one configured client connection, not the
  whole connection array.
- ADS tag import works for a stopped project through deterministic offline
  symbol import, refreshes the canvas, and opens generated Structured Text so
  diagnostics can refresh.
- Endpoint summaries use protocol-specific allowlists. ADS allowed clients use
  a humanized summary rather than raw JSON. Notifications use user-facing
  protocol names and correct singular/plural grammar.
- Schema refresh does not reset an active add form unless protocol or prefill
  changes. Successful Test feedback does not expose internal lifecycle tokens.
- Successful Save preserves its result and selects/focuses the saved node.
  When the backend omits an ID, topology matching is allowed only when
  unambiguous: the saved connection is the one connection of its protocol in
  the project's configuration whose saved parameters agree with every
  submitted value they hold, else the only connection of that protocol; two
  candidates name none.
- The ADS port typed into a browse pane is read by Rust as the user types: an
  empty field is port 851, and any other text must be a whole number from 1 to
  65535; otherwise the pane shows why and offers no browse.
- Active form validation takes precedence in the header issue indicator, with
  concise text and complete recovery help. Filter wording is neutral and
  grammatically correct.

### 5.5 Graph authority, evidence, and identity

- The extension MUST contribute the internal command
  `trust-lsp.networkCanvas.open`; its user-facing title remains
  `Open Devices & Connections`. Devices & Connections owns communication
  setup in-canvas and MUST NOT import, invoke, or direct users to the retired
  Communication panel.
- Wizard-stage progression alone MUST NOT manufacture `running`,
  `connected`, or green state. A runtime becomes running/connected only from
  runtime lifecycle evidence: its `status` answer that names its program's
  state, a managed runtime's state (§6.5), or the simulator's lifecycle and its
  own report. Its health is no such evidence, since a runtime reports
  `connected` whenever it answers `fleet.topology` without a fault. A runtime
  that no evidence describes (one that only another runtime reports, one whose
  control endpoint is switched off, or one whose `status` answer names no
  program state) reads `Status unavailable`, dashed, `Unknown` while its
  health says that nothing answers it, or `Error` or `Degraded` while it or its
  connections report one; it is never `Running` or `Stopped`, the summary does
  not count it as running, and no search starts from it (§2) (30 November
  2026: a runtime that only another runtime named read `Running` in green).
  The simulator's own `status` answer names its state as any runtime's does,
  also where its node names no endpoint: held at a breakpoint it reads
  `Paused`. A field device becomes connected only after the runtime reports
  real I/O values.
- Runtime health MUST roll up raw endpoint health before any display search or
  protocol filter. Host health represents machine reachability and MUST NOT
  inherit a child endpoint's degraded state. The roll-up is `error` when the
  runtime or any of its connections reports `error`, else `degraded` when any
  reports `degraded` or `runtime_unreachable`, else the runtime's own state
  when its own word names one (`connected`, `simulate`, `stopped`, `pending`
  or `unknown`), else `connected`, `simulate`, `stopped` (for
  `configured_policy`) or `pending`, the first that a connection reports
  (26 October 2026: the canvas used to let a connected connection outrank the
  runtime's own state; a running simulator stays `Running`).
- Search is non-destructive: nonmatching endpoints, their external
  counterparts, and their wires are dimmed for presentation while their raw
  health and warnings remain in the runtime rollup. Protocol filtering MAY
  remove nodes from the visible count, but MUST report hidden endpoint,
  attention, fault, warning, and error counts. The filter hides the
  connections of the protocols it names, the devices on their buses, the links
  that reach a hidden item, the mesh bus without a shown connection, and the
  systems that only hidden links or a hidden mesh bus reach; it never removes
  an issue from the issues list (§5.11).
- Connector state, health, confidence, and point counts MUST survive topology
  projection into endpoint-node data. Product labels include `Ready`,
  `Needs attention`, `OK`, `Degraded`, `Port reachable only`, and
  `Known address`; raw values such as `port_reachable`, `tcp_connect`, and
  `tcp-only` MUST NOT be shown. Signal summaries report good points separately
  and combine degraded and unavailable points as `<N> need attention`, for
  example `1 good, 2 need attention`.
- A host saved by §5.2 shows its name and address together, including while
  it holds no runtime. An empty host shows `No runtime` without claiming reachability.
  A reachable local host is headed `This computer`. Other reachable remote hosts
  are headed `Computer <IP>`. The local host is the host whose ID this computer's
  runtimes report (specification 11), else the host of the project's
  configuration, which is read on this computer, else the host that the
  simulator reports. An unnamed remote host is headed by its first address that is not
  a loopback address, and `Computer <host name>` when it reports none. The raw
  hostname remains supporting detail. An unreachable configured peer keeps its
  configured label and MUST NOT be relabelled `This computer`.

### 5.6 Graph projection, merge, and fallback

- Fleet projection MUST preserve host, runtime, endpoint, shared-system,
  external-system, and link identities. A runtime MUST NOT also appear as an
  external system, unrelated external systems remain visible, and every
  emitted link endpoint MUST name an emitted node.
- At the display ingress, the extension clones and normalizes every topology
  response without mutating the received payload. The same idempotent
  normalization applies whether the canvas receives one response or merges
  several responses; adding or removing an overlay or peer MUST NOT change the
  identity scheme. Each container is scoped by `(host_id, container_id)`, and
  every runtime is scoped by its lossless owner tuple
  `(host_id, optional container_id, runtime_id, optional instance)`. The
  instance tells apart the runtimes of one host that report the same runtime ID
  (specification 34 ARCH-15): it is the stable runtime ID that the runtime's
  report or probe carries, and without one the control endpoint through which
  the panel reached it; a runtime that no target reached, such as one that only
  the project's configuration or another runtime's discovery reports, has none.
  That tuple scopes the runtime's endpoints and its configured mesh externals.
  Each link endpoint is resolved independently; the normalized link identity
  includes the raw link
  identity and every uniquely resolved endpoint-owner tuple. Shared-system IDs
  remain global, while each `used_by` runtime reference is rewritten to its
  unique owner tuple. Tuple encoding MUST be injective; display sanitization,
  case folding, or a truncated hash cannot establish identity. The normalized
  clone replaces wire IDs only inside the merge/render model; names, addresses,
  state, detail, security, and other product values remain unchanged.
- This normalization applies to supported topology schema versions 2, 3, and
  4, including older payloads with unscoped `external:mesh:<index>` identities
  and links without IDs. Version 2 links receive a lossless scoped identity;
  version 3/4 link IDs are scoped rather than trusted as globally unique.
  Exact endpoint containment on either end of a link identifies that endpoint's
  owning runtime; `source` metadata may corroborate but cannot override
  containment. A global shared or external endpoint that is not contained by a
  runtime retains its global identity unless it is a configured mesh external
  paired with a uniquely owned runtime endpoint. A link whose two endpoint
  references resolve uniquely to different runtimes is valid and retains both
  owner tuples; ambiguity exists only when an individual reference has zero or
  multiple plausible owned targets where an owned target is required.
  Equal container names, resource names, endpoint IDs, link IDs, or
  configuration indexes under different hosts or containers MUST NOT collapse
  nodes, redirect links, duplicate handles, or hide status/detail. The
  complete owner of a runtime is its whole owner tuple, instance included.
  Repeated snapshots from the same complete owner deduplicate; two runtimes of
  one host that share a resource name but differ in stable runtime ID or in
  reached endpoint are two runtimes. If a runtime or endpoint reference has
  more than one possible owner in one response, the extension retains the
  unambiguous host/runtime projection but omits every affected link
  instead of guessing. It also omits an affected configured-mesh external and
  removes an ambiguous runtime reference from shared-system `used_by`; unrelated
  links, external systems, and shared systems remain visible.
- Merging fleet snapshots uses the highest input schema version, unions hosts
  and runtimes by identity, deduplicates links and external systems by identity,
  and unions each shared system's `used_by` set. A host keeps the facts of the
  first snapshot that names it; the project's own runtime and its configuration
  come before the other configured runtimes. Configured and live endpoints for
  the same runtime remain on that runtime: the project's configuration describes
  the project's own runtime when it answers at the project's control endpoint
  under the configured runtime ID, and the simulator while it runs the project.
  The configuration joins that runtime where it runs, on a board's or another
  computer's host as on this computer's, and in its container when it runs in
  one, since the runtime works there exactly as on this computer (specification
  34): the canvas draws one runtime, whose connections carry the parameters that
  the project's files hold beside the live ones (§5.9), and the host that the
  configuration was read on still stands for this computer (§5.5). (9 December
  2026, checklist G557: the configuration joined only a runtime on the host that
  it was read on, so the canvas drew a board that ran the project beside a
  stopped copy of it on this computer, and the board's connections had no
  parameters from the project's files, so that a Save of one, while the board
  ran other settings, was refused as a changed connection.)
- A runtime that answers directly and appears in a sibling's discovery
  report is one runtime. Reconcile discovery with the answering instance
  using its stable ID. A matching display name or resource name alone
  never establishes ownership. An unrelated discovered runtime must not
  gain local Start, Stop or Run target. Discovery alone does not establish
  a working control connection.
- When the answering resource differs from the configuration on disk,
  the separate project card must be clearly identified as a configuration.
  It cannot borrow the running state, control address, commands, cycle time
  or run target of the answering program. Preserve the project's connections.
- Each runtime's connector reports attach to the endpoints of that runtime's
  report with the same protocol; an ADS report of a supervisory server describes
  `ads_server`, and an OPC UA report of a supervisory client describes
  `opcua_client`. A report attaches to at most one endpoint, and a stronger
  match comes first for every endpoint, so a weaker match never takes a report
  that a stronger one claims: the report whose connection name (`display_name`)
  equals the endpoint's name, then the report whose target equals, contains, or
  is contained in the endpoint's address or its `endpoint_url`, `broker`,
  `host`, `listen`, or `interface` parameter, then the first unused report of
  the protocol. A disabled endpoint runs no connection and takes no report in
  any of these steps, so a report goes to an enabled endpoint. A report with an
  unknown or missing state, health, or confidence attaches nothing to the
  endpoint it claims and is shown as an error on that endpoint, or on its
  runtime when it claims none (specification 11, "Connector status and discovery
  truth contract").
- A configured endpoint overlaid on a running simulator retains the running
  runtime state and explains that restart is required; it MUST NOT report the
  runtime as stopped.
- A configured but unreachable peer is synthesized as `unknown`, never green
  or assumed stopped. Authentication failure is an error with distinct
  missing-token and rejected-token recovery text. A reachable peer uses its
  real topology instead of a synthetic node, and a target without an endpoint
  produces no peer node.
- A reachable runtime that answers `status` but reports `unsupported request`
  for `fleet.topology` stays visible. Show the reported platform, program state,
  cycle, control address and I/O drivers on that runtime. Mark the missing
  topology in context. Driver health alone does not prove a field connection.
  Never invent links, parameters or connection actions from that answer.
  A full report replaces this view. Other failed or invalid answers retain
  their error. The same rules apply to the selected target and other runtimes.
- Synthetic authentication-error nodes retain their control endpoint for
  inspector actions. Peer topology failure remains an inline error while the
  local view stays visible.
- A new project without a configured runtime shows one neutral local
  `Simulator` node. A stopped local control socket is a neutral stopped state,
  leaks no socket path, and does not consume the fault channel: a start failure
  of kind `stale_runtime` whose message says that the local simulator or
  runtime is stopped, or that a runtime at a local socket is not reachable, is
  that state. A running local simulator is connected.
- While the project runs in the simulator (the `simulate` run mode), the
  project's configured runtime is the simulator's node until the simulator
  reports itself: it is named `Simulator`, shows the simulator's lifecycle,
  offers its Start and Stop, and carries its session and run-target marks. A
  Connect to that runtime refused for its token makes it the runtime connected
  to, under its own name: `Set auth token` first, Connect as the retry (no
  Start fixes a refused token).
- Live local-simulator topology replaces the matching stopped project overlay
  rather than creating a twin. Configured endpoints waiting for restart remain
  visible, duplicate live endpoints are removed, and raw Structured Text
  resource names do not replace the `Simulator` product identity even when
  runtime mode is absent. A configured endpoint duplicates the live endpoint
  that has its protocol and its place in the configuration, which both
  topologies number in configuration order (specification 11, "Offline
  communication operation and fleet-topology truth").
- Managed local runtimes share the existing `This computer` host. While no
  report draws that host, as while the project's runtime runs on a board, it is
  drawn with the ID of the host that stands for this computer (§5.5), so that it
  keeps one identity whether or not the board answers. Selection is projected as
  one run-target flag. A managed runtime already present in fleet topology is
  not duplicated and retains managed ownership, lifecycle, and log controls. A
  different live managed runtime does not erase the stopped project runtime.

### 5.7 Link and counterpart truth

- Dashing means live topology is not yet proven. Only an established
  `connected`, `degraded`, or `error` status proves a point-to-point link and
  renders it solid; every other status, including an unrecognized future
  status, fails closed and renders dashed. A proven link expresses health
  through its distinct status tone and detail.
- A mesh peer link joins a mesh endpoint to a peer. A truST Cloud policy
  starting at a runtime remains a separate link even when it uses mesh
  transport. It cannot change the mesh fabric's status. Rust supplies
  the fabric, its membership and each link's evidence to both views.
- A mesh fabric remains draft and dashed unless every peer has an established
  `connected`, `degraded`, or `error` status. Every other peer status,
  including an unrecognized future status, fails closed as unproven. A
  multi-peer fabric shows its shared-bus label; a single-peer fabric suppresses
  the redundant label and centers its endpoint handle.
- External nodes use product protocol names rather than driver identifiers.
  Client links name the remote server (`ADS server`, `OPC UA server`); server
  links name the remote client (`OPC UA client`). Local simulated and loopback
  endpoint titles are `Simulated I/O` and `Loopback I/O`, leaving the I/O role
  to the node band.

### 5.8 Server configuration and evidence

- Offline ADS tag import MUST enable `[runtime.ads]`, set
  `config_path = "ads.toml"`, and use
  `worker_tick_interval_ms = 20`.
- Server summaries answer where the server listens and what it exposes. ADS
  summaries include endpoint, AMS Net ID, ADS port, connected-client count,
  and whether evidence is only self-test or independently verified.
- An ADS server exposes globals: its summary's `Exposed globals` counts and
  names them, as `2 globals: global.TankLevel, global.PumpRunning`, and reads
  `None` while it exposes none, since an empty list publishes no symbol. An
  OPC UA server publishes globals and program variables whose names its
  patterns match, and every variable while it has no pattern (specification
  11, "OPC UA server surface, security, and cold start"): its form's field and
  its summary say `Published variables`, which counts and names the patterns,
  as `2 patterns: TankLevel, Main.Speed`, and reads
  `Every variable, at most 128 nodes`, with its `Max nodes`, while there is
  none.
- Live ADS server evidence, including connected-client and verifier fields,
  MUST survive topology, canvas, and rendered endpoint-node projection.
- Re-applying ADS or OPC UA server configuration MUST remove topology-only and
  secret-presence evidence such as `clients_count`, `clients_summary`, and
  `username_set`; it preserves configured exposure and adds reviewed writable
  names only.
- `Expose selected` of a server's `Choose globals` and `Add channels` of an
  EtherCAT bus's `Browse channels` change the connection whose pane they came
  from, as its inspector's form does (§5.9). The canvas writes them into the
  connection owner's project files. If that project cannot be identified,
  explain why and leave every project unchanged. Expose
  adds the chosen globals, each without its `global.` prefix, to the server's
  lists with `comm.apply` `expose`
  (specification 11, "Communication apply mutation and security"): the
  section that the project's files store for the server keeps every other
  setting, its login, whether it is enabled and the ADS server's client
  routes among them, and on the ADS server the globals are writable too when
  the user allows writes. Where the files store no section for the server, a
  server that only the running runtime reports is written into them from the
  runtime's parameters, and the pane of any other says
  `Configure the {server} first, then choose globals to expose.`; while the
  project's files cannot be read, Expose writes nothing and the pane says why.
  `Add channels` names the bus's `io.toml`
  instance (`{protocol}:{index}`) with the parameters that the canvas showed of
  it, the ones that the files held, else the runtime's: `comm.apply` writes the
  channels on that bus, from those parameters, and keeps whether the bus is
  enabled; it refuses a bus that has changed since, with nothing written (`This
  connection changed since it was shown; open it again.`). The channels of a
  SubDevice that a search found go to the bus of the project's files on that
  SubDevice's adapter, as its files hold it. Where the files configure no bus on
  that adapter, nothing is written and the pane says `The project's files
  configure no EtherCAT bus on the adapter {adapter}. Add the bus, then choose
  its channels.`; where they configure several, it says `Several EtherCAT buses
  of the project use the adapter {adapter}. Choose the channels from the bus on
  the canvas.` The panel's `Add channels` names the bus's instance in the same
  way, with the parameters of the bus as the panel showed it. (9 December 2026,
  checklist G556: with two EtherCAT buses, `Add channels` on the second wrote
  the second bus's settings and channels over the first; a found SubDevice's
  channels wrote the SubDevice's identity over the first bus; and Expose and
  `Add channels` on the canvas wrote the running runtime's settings over the
  project's, while a runtime deployed from another folder ran other settings.)
  (9 December 2026, checklist G567: Expose wrote the server's whole section
  from the canvas's view of it, which shows of a login only that it is set: it
  deleted the stored login of an OPC UA server that allowed anonymous access,
  was refused for one that did not, wrote the running runtime's server over a
  stored disabled one that the canvas did not draw from the files, and wrote
  each default limit of the ADS server into the file.)
- `Browse channels` of an EtherCAT bus lists the modules and channels that the
  project's `io.toml` configures for that bus (specification 11,
  `comm.browse_symbols`): its browse names the bus's `io.toml` instance
  (`{protocol}:{index}`) and no target, since a bus's settings are no browse
  target. The pane of a SubDevice that a search found lists the bus of the
  project's files on that SubDevice's adapter, the bus that its `Add channels`
  writes. Where the pane has no such bus, it lists nothing and says why: in the
  words of `Add channels` for a bus without an identified owning project,
  for a node that names no `io.toml` instance, for a bus or SubDevice
  without settings or adapter, and for an adapter on which the project's files
  configure no bus, or several; with the reason when no project folder is open
  or the project's files cannot be read. The canvas asks for the browse that a
  pane sends with `browse_request` (§5.15). The project of a browse is the
  runtime project of the active file's workspace folder, as the language server
  finds it (`trust-lsp.projectRoot`: the folder when it holds `runtime.toml`,
  else its `bundle` folder), else the first workspace folder; the browse runs
  in it, so an OPC UA browse uses the certificate store that the runtime keeps
  there (specification 11). A failed browse that the runtime
  does not classify (specification 11) is titled with what was browsed:
  `EtherCAT browse failed`, `OPC UA server browse failed` for the OPC UA
  server's globals, `ADS server browse failed`, and `OPC UA browse failed` for
  an OPC UA client connection. (10 December 2026, checklist
  G566: the canvas sent the bus's settings as the browse's target, which
  `comm.browse_symbols` refuses with `unknown field adapter`, so `Browse
  channels` listed nothing, and a browse that names no bus lists the first.)

### 5.9 Forms and add-picker taxonomy

- Each runtime owns its connection actions independently of which program
  is selected for Run or debugging. In Edit, show an empty connection slot
  on every runtime that can take additions, including several on the same
  computer at once. Choosing that slot must leave the run target, existing
  session and all other programs unchanged. Show the computer and program
  in the menu and form. Adding from a connection uses its parent runtime.
- Use each runtime's own reported communication schema or its matching
  project's offline schema. A managed program has its own project even
  when stopped. Show its saved connections again on refresh and reopening.
  A reserved address does not prove that the managed process owns a reply.
  Only use its live report and offer Test or Apply when the managed program
  is running. Otherwise retain offline editing of its own project, even
  if another process answers on that address.
  Do not borrow the selected controller’s catalog, project, simulation
  service or credentials for another program. If configuration cannot be
  read, explain why on that program in Edit. A status report alone proves
  neither configuration support nor a successful connection.
- Saved simulated plants stay with the workspace program when the Run
  target changes. During refresh, keep the saved plants visible. Only show
  live readings from their current runtime. If the endpoint changes, use
  the saved configuration without the old readings until the new status
  arrives (specification 47 §20.6).
- Rust binds the menu, form and actions to that runtime and its connections.
  Save, Enable, Disable, Remove, tag imports, channel changes and simulated
  plants use the owning project. Only offer project writes when the
  project is known. A live controller without a local project can still
  accept its own supported Test and Apply operations. Name the live
  destination and keep applying to a controller distinct from saving to disk.
  Recheck the destination and supported actions on submission. A missing,
  ambiguous or changed owner, project, endpoint or withdrawn capability
  must never redirect a command. Keep unrelated programs untouched and
  tell the user how to recover.
- Changing between the inspector, connection picker, Filter, Discover, runtime
  setup and Edit must expose the requested controls. A focused item remains
  legible when the drawer opens. Show whose connection is being inspected.
  A failed connection entry retains the typed address for correction.

- Editing a rejected add form hides only its stale apply fault; unrelated
  live faults remain visible.
- A conditional schema field is rendered, required, validated, and serialized
  only while its `visible_when` predicate matches the selected backend. Rust
  declares the predicate with the field; the panel uses it only to show or
  hide the field while the user types, and on submit Rust evaluates it again
  and ignores the values of hidden fields.
- Rust converts each submitted value by its field's schema type. A value that
  does not fit the type, such as text in a number field or a list that is not
  valid JSON, is a field error of that field; it is never sent as text. The
  items of a list that the catalog describes (specification 11) are checked
  the same way: a required property left empty, a value outside a choice's
  options, an item that sets none or more than one of the properties of which
  it must set exactly one, and an entry of a number list that is not a whole
  number of 0 or more are field errors of the list. An empty property that is
  not required is left out of the item. The list editor offers each such
  property beside the one the item starts with, as `Source CIDR` beside
  `Source IP` for an allowed ADS client.
- Runtime discovery is a separate action, not a protocol card. Empty picker
  groups are omitted. Unknown protocols are never dropped and appear last in
  an advanced `Other choices` group.
- The connection menu shows applicable groups from `Simulation`, `Devices and I/O`,
  `Read tags from another PLC or server`, `Share truST values`,
  `Send and receive messages`, and `Advanced integrations`. Entry titles,
  badges, and purposes stay as listed here. New entries (`Modbus RTU`,
  an EtherCAT device from its ESI file) are added beside them, never in their
  place. Picker and form texts both come from the Rust catalog.
- The add form's Save and `Apply to running runtime` apply `add` to a protocol
  that holds several instances and can be added to, and `upsert` to any other
  protocol; an edit applies the action it names.
- `Apply to running runtime` of a configured connection applies the form's
  values and leaves the connection on or off as it is, as an edit of a device
  in CODESYS or TwinCAT keeps whether it is enabled. For an I/O connection of
  `io.toml` it applies `edit` to the connection's instance, which keeps its
  `enabled` (specification 11, communication apply mutation), in the canvas's
  inspector and in the Devices & Connections panel's form alike; a protocol
  that one section of the project's files configures takes its `enabled` from
  the form's values, as its Save does. Only Enable turns a disabled connection
  on. (16 December 2026, checklist G535: the Apply sent `upsert`, which writes
  the instance enabled, so applying a disabled connection's values to the
  running runtime turned it on, and the runtime started it at its next start.)
- The canvas's forms send one request at a time. From a form's Save, Enable,
  Disable, `Confirm remove`, Test or `Apply to running runtime` until its
  answer is shown, those actions of every form are disabled and a second click
  sends nothing; the form can still be closed. A successful Save or
  `Apply to running runtime` of the add form closes it and selects the
  connection that it added (§5.4), whose inspector form then edits that
  connection, so that the form's device is added once, as a device added in
  CODESYS or TwinCAT becomes a device of the tree. Rust names the node of the
  connection that an Apply added from the runtime's answer, as it names a
  Save's. (9 December 2026, checklist G540: a double click on the add form's
  Save, or its Apply followed by its Save, added the device twice, and a double
  click on `Confirm remove` also removed the next connection of the protocol,
  which took the removed one's place in `io.toml`.)
- The inspector's form names the connection it shows by that node's identity.
  Its Save, Enable, Disable, Remove and `Apply to running runtime` act on that
  connection and no other: for an I/O connection of `io.toml`, on the configured
  instance that Rust resolves from the identity (`{protocol}:{index}`,
  specification 11, communication apply mutation); for a protocol that one
  section of the project's files configures, such as the OPC UA server in
  `runtime.toml`, on that section. A connection that the drawn simulator shows
  before it is saved, the add form's draft or the first device the user asked
  for, is added as the add form adds it. Each of these requests about an I/O
  connection of `io.toml` carries the connection's parameters as the canvas
  showed them, as the store that the request writes held them: Save, Enable,
  Disable and Remove, which write the project's files, carry the parameters
  that the project's files held, and `Apply to running runtime` carries those
  that the running runtime reported. The node's summary shows the running
  runtime's parameters, which differ from the files' while the runtime runs
  other settings, as a runtime deployed from another folder does. A connection
  that only the running runtime reports, which the project's files do not
  configure, carries the runtime's parameters in a write into the files as well,
  so that the write acts only on a connection of the files that has them. The
  runtime refuses such a request, with nothing written or applied, when that
  instance no longer has them: when another window, a text editor or the Web IDE
  removed a connection before it, so that its index names the next one, or
  changed the connection since the form was shown (`This connection changed
  since it was shown; open it again.`). A connection whose parameters the view
  does not give, as one that the drawn simulator shows, carries none. The
  Devices & Connections panel's form, which keeps this section (§5.14), does the
  same with the parameters of the store that it writes, and after its own `Apply
  to running runtime`, Enable or Disable it shows the connection again as the
  runtime stored it: with the answer's `params`, so that its next action names
  what it wrote, and on or off as that action left it, so that after an Apply
  the form of a disabled connection still offers Enable and no Disable.
  (9 December 2026, checklist G549: such a form's Remove
  removed the next connection of the protocol, and its Save wrote over it.)
- The inspector's form of a connection that the project's files configure shows
  and edits the parameters that the files hold, as CODESYS and TwinCAT edit the
  project's device configuration: Save and Enable write them into the files,
  Disable and Remove disable or remove the connection there, and `Apply to
  running runtime` applies them to the running runtime. While the running
  runtime runs other settings for that connection, as a runtime deployed from
  another folder or to a board does until its next deploy, the form says so
  above its fields: `The running runtime runs other settings for this connection
  than the project's files hold. Save writes the settings below into the
  project's files; Apply to running runtime applies them to the running
  runtime.` Two numbers of one value, such as `2` and `2.0`, are the same
  setting. A connection that only the running runtime reports shows the
  runtime's parameters. Rust gives the canvas's node the parameters that its
  form shows and the sentence; the inspector draws them. (9 December 2026,
  checklist G555: the form showed the running runtime's parameters, so that a
  Save of one changed field wrote the runtime's values of every other field over
  the project's changes not yet deployed.)
- A secret that the project's files hold for a connection of `io.toml`, such as
  an MQTT connection's password, comes to the form as `<redacted>`
  (specification 11, "Fleet endpoint parameters"), which its secret field shows
  masked; the stored value never reaches the canvas. A Save or Enable that
  leaves the field as it came keeps the stored secret, and one whose field was
  typed over writes the typed one. Where the connection's destination or login
  changed, such as its broker or user name, or where nothing is stored to keep,
  the field is refused with the reason, and nothing is written (specification
  11, communication apply mutation). (10 December 2026, checklist G578: a Save
  of an MQTT connection's form wrote `<redacted>` over its stored password.)
- A secret that a form would send over plain TCP to a runtime on another
  computer is never sent: the form names the secret's field with
  `Secret fields cannot be sent over an untrusted remote plain-TCP channel.`,
  and nothing is applied. The marker `<redacted>` is no secret in an Apply of
  an `io.toml` connection, as the runtime keeps the stored value in its place,
  so such a form that keeps a stored secret applies at a runtime on another
  computer. In a Test, whose probe reads the value it is given, and in an
  Apply of a protocol that `runtime.toml` configures, which takes the text as
  it is given, it counts as one (specification 11, communication apply
  mutation and security). (14 December 2026, checklist G580: such a form could
  not be applied at a runtime on another computer.)
- The form writes into its owner's project and applies at that owner's
  control endpoint. A connection of a different owner from the one named
  in the form, a node that needs but lacks a configured `io.toml` instance, and
  Remove or Disable of a connection that is not saved yet are refused with the
  reason, and nothing is written or sent.
- The OPC UA server's form shows of a login that the project's files save for
  the server neither its user name nor its password, of which the topology gives
  only `username_set`. A Save or Enable keeps each of the two that its fields
  leave empty, so that a new password alone changes only the password, and
  `Remove saved login` saves the server without the saved login, which a server
  without anonymous access allows only with a new user name and password
  (specification 11, communication apply mutation). (10 December 2026, checklist
  G570: a Save of the form deleted the saved login, or was refused until the
  user typed it again.)
- The OPC UA client's form shows each connection as the topology gives it, with
  the authentication class `auth` and `username_set` but without its user name
  or password, and a Save or Enable writes the connections as the form shows
  them. A connection that keeps its `name`, its server (`endpoint_url`) and
  `auth = "username"` keeps the saved user name that its fields leave out, and
  its saved password while its security also stays the same; a connection moved
  to another server, or renamed, needs its login again, and one whose security
  changes needs its password again (specification 11, communication apply
  mutation). (10 December 2026, checklist
  G584 and G570: a Save of the form was refused for the topology's
  `username_set`, and without it until the user typed each connection's login
  again.)
- Within the tested canonical taxonomy, `Devices and I/O` orders Modbus TCP
  before GPIO; client choices belong to `Read tags from another PLC or
  server`, server choices belong to `Share truST values`, MQTT belongs to
  `Send and receive messages`, and Mesh / Zenoh belongs to
  `Advanced integrations`.
- OPC UA server/client cards use `UA OUT`/`UA IN`; ADS server/client cards use
  `ADS OUT`/`ADS IN`. Direction copy explains sharing values versus reading
  tags.
- Advanced entries use the product titles `Mesh / Zenoh`, `OpenOT`,
  `Realtime T0`, and `Runtime cloud`, with badges `MESH`, `OT`, `RT`, and
  `CLOUD`. Their purpose copy respectively explains peer networking, OpenOT
  evidence, deterministic exchange, and federation without backend-review
  language.
- The OpenOT form's **Ring size (bytes)** is `[runtime.openot] capacity`, the
  size of the shared-memory ring in bytes, and takes every size from 1 to
  4,294,967,295 bytes, the most that the ring's header records; its help says
  that the newest records take the place of the oldest when the ring is full.
  (16 December 2026, checklist G591: the form named it a count of records and
  refused rings above 1,000,000 bytes, which the runtime runs with.)
- Canvas protocol names spell out `ADS client` and `ADS server`. Equivalent
  benign ADS and OPC UA server endpoints share a non-alarm accent.

### 5.10 Failure and recovery truth

- Runtime start failure preserves the graph, marks the runtime node as error,
  and exposes an inline retry action rather than replacing the surface with a
  failure screen.
- The banner shows the simulator's failed start with `Retry` and `Open logs`;
  else the reports that cannot be read, those of the other runtimes after
  `Peer topology degraded:`; else, while the panel draws the simulator for the
  project, `Simulator is stopped.` with `Start simulator`, or
  `Simulator running.` with `Stop simulator`.
- Failure or malformed output from managed-runtime status discovery is
  `Status unavailable`, never `Stopped`. Sidebar and graph lifecycle actions
  remain disabled until an authoritative status refresh succeeds.
- Start failures classify missing executable, address/port conflict,
  workspace permission, stale runtime/timeout, and other spawn failure as
  `missing_binary`, `port_conflict`, `workspace_permission`,
  `stale_runtime`, and `failed_spawn` respectively.
- The time limit of a simulator Start's wait for its debug session does not
  count the toolchain check and install that the launch runs before the
  session exists (specification 44 §4.6). It counts from their end. So a first
  Start whose install takes longer than the limit starts the simulator,
  reports it running and opens Live Values. Before this rule (G515, 8 December
  2026), such a Start reported `A stale runtime or debug session blocked
  startup.` while the simulator came up.
- A Start of the simulator whose debug session ends while the extension
  watches it settle (within 2.5 s after the first I/O state request answered)
  is a failed start, `failed_spawn`: `Simulator stopped during startup. Check
  the runtime port or target settings.` The language server names the kind and
  the message (`trust-lsp.runTargets`, action `failure` with
  `sessionEnded: true`, §6.9); the extension only watches its own session.
- An unreachable OPC UA client test reports that the OPC UA server is not
  reachable and MUST NOT expose raw backend status tokens such as
  `BadNotConnected`.
- `Test` of an OPC UA client tests its first connection, whose parameters
  `comm.test` reads, from the summary and from the edit form alike
  (26 October 2026: the edit form used to send the whole list of
  connections, which the test could not read).

### 5.11 Layout of the redesigned panel

The owner approved this design on 16 October 2026 from a mockup, with the
condition that no information is lost (§5.16): "im happy with it, but you need
tomake sure we dont loose any information".

- The panel keeps its tab title `Devices & Connections`; Live Values chooses
  its column by that title (§4.1).
- A toolbar runs across the top: the project name; search with `Clear search`;
  `Filter`; the issues button; a `Topology`/`List` switch; `Search for devices`; and `Edit`/`Done`. The `truST` wordmark is not repeated.
- The project name lists the truST projects of the workspace; choosing one
  shows that project. Rust uses the chosen project for the topology, the
  configuration, and the runtimes this computer manages, so they can no longer
  come from different folders. The list holds the projects of every workspace
  folder: the folder itself when it holds a `runtime.toml`, and each direct
  subfolder that holds one; until a project is chosen, or when the chosen one
  is no longer listed, the first is shown. The chosen project's folder is its
  fleet root: its `fleet.toml`, when present, lists the runtimes this computer
  manages, and otherwise the fleet is the project alone; `Add a runtime`
  writes under the chosen project, not under the first workspace folder.
- Search covers computers, runtimes, connections, links, devices, signals, and
  issues, with one dimming rule decided in Rust (§5.5); its placeholder is
  `Find on canvas`. Ignoring case, an item
  matches when its cells in `List` (§5.14) other than its kind, the texts of
  its issues, or, for a connection or a device, its inspector rows (its
  settings and signals) contain the search; a connection also matches by its
  protocol identifier. A runtime matches when its computer matches, a
  connection when its runtime matches, and a device on a bus when its
  connection matches. A link is lit when it or one of its ends matches; an
  item is lit when it matches or a lit link reaches it; a computer or a
  runtime is lit when something it holds is lit. Every item that is not lit
  is dimmed, and the search reports how many lit items the filter shows.
- The summary strip on the canvas keeps the computer, runtime, and connection
  counts and adds the running, fault, and warning counts. It counts the
  connections that the filter shows, the runtimes whose program runs (also
  with a failing connection), and the faults and warnings of the issues list.
- Right-click on a runtime opens a small menu: `Add device or connection…`,
  `Set as run target`, `Settings`, and `Focus`. Edit slots hide while the
  inspector or another panel is open, as today (§5.3).
- The canvas fills the left. It groups computers by network, draws each
  computer as a frame holding its runtimes, and draws devices, links, the mesh
  bus, the summary strip, the banner, and the zoom controls. Below the network
  a tray lists the boards found on this computer's USB (§5.12).
- A computer belongs to the network band of the IPv4 subnet of its first
  address that is not a loopback address, from the addresses it reports or else
  its runtimes' control endpoints, with the prefix its runtime reports or else
  `/24`; the band is named `Network · <subnet>`, such as
  `Network · 192.168.10.0/24`. A computer without such an address belongs to no
  band.
- One inspector panel, 380 px wide, fills the right while an item is selected.
  It holds every fact and every action of that item. Only one right-hand panel
  is open at a time; opening Add, Discover, Filter, a browse panel, or the
  inspector closes the panel that was open, so panels never cover each other or
  the canvas.
- Colours come from the shared `--trust-*` roles and follow the VS Code dark,
  light, and high-contrast themes. The dark rendering of the approved mockup is
  the reference look. Every status colour comes with a word.
- A fault appears once on its item and once in the issues list. The issues
  button shows the number of faults and warnings and opens a list of all of
  them, grouped by item, each with `Show` and its recovery action; it never
  shows only the first fault. Lifecycle failures also keep their banner with
  `Retry` and `Open logs` (§5.10). A connection or a device on a fieldbus whose
  health is `error` is a fault, and one whose health is `degraded` a warning,
  reading `<name>: <detail>`. A runtime's own failure is a fault: a failed
  start (with `Retry`), a refused or missing token (with `Set auth token`), a
  status that cannot be read, a faulted program, or an error that the runtime
  reports itself; a running runtime whose connection fails raises no issue of
  its own. A report that cannot be read is a fault of the item it names, or of
  the group `General` for no item, which comes first.
- `Show` and `Focus` zoom to the item. Tab reaches every item, Enter opens its
  inspector, and Escape closes the open panel. A click on the empty canvas
  closes the inspector. Dragged positions are kept for the project when the
  panel is closed and opened again.
- The canvas text and every inspector row stay readable at 100 % zoom in a
  1280 × 800 window; long names wrap or end with an ellipsis and show the full
  text on hover.

### 5.12 Runtimes, computers, and chips

Every runtime is drawn and handled the same way, whether it is the Simulator, a
runtime this computer runs, a trust-runtime on another computer, or the truST
firmware of a chip (specification 34 ARCH-11 and ARCH-14). Nothing in the panel
is specific to boards.

- Every host, a computer or a chip, can hold several runtimes (owner, 17
  October 2026: "every host shall be able to have several runtimes"). Its
  frame holds all of them side by side; nothing in the panel assumes one
  runtime per host, and host actions (§5.14) offer another
  runtime at its destination (specification 34 ARCH-15).
- A computer frame shows its name and address (§5.2), `This computer` or
  `Computer <IP>` (§5.5), or the
  chip name and address for a chip, and shows the platform (board, operating
  system and architecture, or chip) and a `Reachable`/`Unreachable` pill. Its
  inspector shows the address, state, runtimes, connections, host name, board,
  operating system and architecture, temperature, up time, and load when the
  runtime reports them. A host is a chip when one of its runtimes reports, as
  the `platform` of its `status`, the name of a chip of truST's chip files
  (specification 34 TARGET-03): the frame is then headed by the chip's model
  and address, such as `STM32U5A9 192.168.10.31`, its platform reads
  `STM32U5A9 chip`, and its runtimes have the chip icon.
- A container that holds one runtime is drawn as a chip on that runtime's
  card; only a container with several runtimes is drawn as a frame. Both keep
  their inspector. Its kind is `Container`, and its rows are, each when the
  report gives it: `Image`, `State` (the container's state as reported),
  `Restart policy`, `CPU limit`, `Memory limit`, `Mounts` (joined with commas),
  and always `Runtimes`, how many it runs. Its hover card shows `Image` and
  `State`.
- A runtime card shows its name, a kind icon (Simulator, computer, or chip), its
  state with the current cycle time, its link and control address (host and
  port, §5.1), the `Run target` badge when selected, and the pending or `DRAFT`
  look of §5.3. The state is one title-case word of the runtime's lifecycle in
  the tone of its rolled-up health (§5.5): `Running`, `Paused`, `Faulted`,
  `Stopped`, `Ready`, `Starting`, `Stopping`, `Status unavailable`, `Unknown`
  for a runtime that does not answer, or `Authentication failed`; a running
  runtime whose connections report an error or degradation reads `Error` or
  `Degraded`. Only a running runtime is green, and a state that nothing proves
  yet is drawn dashed. On the connected controller the runtime card and
  its hover show `Starting` or `Stopping` while the sidebar and inspector
  await confirmation of that command (§6.1). A local control socket's path is never shown as its
  address.
  A card without connections shows `No devices yet` with the search and Edit hint, on the simulator and on a runtime that answers and runs; a
  stopped runtime may have connections that it shows once it runs.
- The runtime inspector starts with its actions: the lifecycle action of §5.1
  (a runtime that the extension does not launch offers `Connect`/`Disconnect`
  for the session and, when it reports `keeps_control`, `Start` (or `Resume`)
  and `Stop` for its program (§5.1), as the owner's plan of 16 October 2026
  states for a chip),
  `Live Values`, `Debug`, and `Deploy` (disabled with
  `Deploy is not available for this target yet.`; the sidebar's `Download` and
  `Online Change` of §6.1 transfer programs). `Live Values` opens the values of the runtime the extension
  is connected to; for another runtime it is disabled and says to start the
  simulator, start the managed runtime, or connect (§4.4). `Debug` launches the
  simulator under the debugger and attaches to another runtime that answers
  with its debugging on; otherwise it is disabled with its reason.
  `Set as run target`, `Settings`, `Identify`, `Logs` (only with a log backend:
  the simulator's debug log and a managed runtime's log), and `Focus` follow as
  smaller buttons. Credential recovery becomes the primary action after an
  authentication failure.
- `Identify` asks the runtime to show where it is (specification 11,
  "Identify"): the panel sends `identify` with `{"duration_s": 10}`, ten
  seconds, over the runtime's control endpoint, with the token the extension
  stored for it, and shows the runtime's answer as the notice of the runtime's
  inspector (§5.13). An accepted request reads `Identifying <runtime>: its
  identify output blinks for 10 seconds.`, with the seconds the runtime reports.
  A refusal shows the runtime's own text as it is, for example `identify is not
  configured: set [runtime.identify] output in runtime.toml` for a runtime
  without the setting and for a chip. The runtime decides every state of the
  resource: running, paused, stopped and faulted all accept it. The button is
  visible for every runtime. It is disabled, with its reason, while the runtime
  did not answer the last round (`Identify is unavailable until the runtime
  answers.`) and while the connection has a role below Operator, the role the
  operation registry names (`Identify needs the Operator role; this connection
  has the Viewer role.`). The right-click menu of §5.11 keeps its four entries.
- The runtime inspector then shows: state and detail (for a runtime whose
  target does not answer or refused the token, the probe's finding, as an
  unreached peer's card gives it; for one whose status nothing read, why: no
  control endpoint is in use, it did not answer in time, or its status has not
  been read; never its configuration's `runtime is not running` beside
  `Unknown` or `Status unavailable`); run target; mode; cycle
  time and its maximum; link and control address; truST version and the update
  it needs, if any (specification 34 TARGET-05): `Update this runtime to truST
  <version>` for a runtime older than this tool or whose version cannot be
  compared, `Update truST on this computer to <version>` for a newer one, in
  the warning tone; up time and fault count; the
  access role with the write and force rights; and the connections count. A
  chip adds its clock and its flash and RAM in use. `On this chip` lists the
  components of its firmware from its chip file and greys out a component the
  chip does not hold, naming it (specification 34 ARCH-14). Recent events come
  from the runtime's event log (TARGET-07).
- The USB tray, headed `Found on this computer (USB)`, lists the chips, debug
  probes, and USB-serial adapters that the USB and serial sources find on this
  computer (specification 11, one search); nothing else on USB is listed. A
  boot loader or a chip's USB controller is named as such, such as
  `STM32 boot loader (DFU)`, and lists the supported chips whose chip files
  name its IDs, with the note that the chip is confirmed when connecting and
  before any installation; a boot loader shows `No truST yet`. While only one
  chip file names a controller's IDs, the item is that chip, with its name and
  its flash and RAM from its chip file: the ESP32-C6 shows
  `ESP32-C6, truST not confirmed` until a connection confirms it. A runtime
  shows its truST version, and a probe or adapter shows what it is and its
  serial ports. Without an item the tray reads
  `No chips, debug probes, or USB-serial adapters on this computer's USB.`
  Nothing is written to a board until the user starts an installation.
- Rust decides each tray item's actions. A debug probe offers `Install truST`,
  and so does a chip's boot loader while a chip file names its IDs. A truST
  runtime that the panel does not show offers
  `Connect`, and a chip whose truST is not confirmed offers `Connect` and
  `Install truST`; `Connect` connects at `usb://<serial number>`, and it stays
  disabled, with its reason, for a device without a serial number and while
  USB control is unavailable. A verified USB serial port can instead open
  the serial confirmation of §5.2. A runtime that the panel
  shows offers `Show`: the runtime the panel reaches at that `usb://`
  endpoint, or the one whose runtime ID the device carries. The item then
  names that runtime and the network address where it is also reachable: the
  address of its network find (a device of the search with the runtime's ID),
  or the address the panel reaches it at. It offers `Update truST` first when
  the runtime's truST version is older than this tool's or cannot be compared
  with it (specification 34 TARGET-05); a runtime newer than this tool is never
  offered this tool's older truST, and its inspector names the update of this
  computer's truST instead. A USB-serial adapter offers nothing.
- `Install truST` opens the installation in the inspector (specification 34
  TARGET-02, TARGET-04, TARGET-05, TARGET-09), in four steps: the chip found,
  with its identity; installing the release firmware, with progress and the
  checked SHA-256 sum; setting up the device settings of `device.toml` while it
  installs (name, each network interface with DHCP or a fixed address, Wi-Fi
  network and password where the chip has Wi-Fi, Bluetooth where it has it,
  the time server, and the detected crystal and Ethernet PHY); and ready, after
  which the chip appears as a runtime. Rust performs every step; the panel shows
  progress and results.

### 5.13 Connections and devices

- A connection (an endpoint of §5.5) is a pill on its runtime that shows the
  protocol and the connection's own name, a status dot, the role word of today's
  tiles (`CLIENT`, `SERVER`, `MASTER`, `PUB/SUB`, `PEER`, `ADVERTISE`,
  `SAME-HOST`, `POLICY`, `I/O`), and the `DRAFT` and `Disabled` marks. A
  connection is marked `DRAFT` while it is a draft of the add flow, or while an
  advanced integration (Mesh, OpenOT, Realtime, Runtime cloud) has no evidence
  yet (`pending`, `configured_policy`, `not_configured`, or `unknown`), and
  `Disabled` while its health is `disabled`. The add flow's draft, the
  connection that it places on a runtime before Apply, is named `New device`,
  with the health `pending` and the detail `Draft: configure and Apply`, so its
  hover reads `Pending — Draft: configure and Apply`; its band reads `DRAFT`,
  and its hover card shows its role, state and detail, its protocol being the
  one the user drops, which the tile's title names.
- A Rust service that holds a service token of a running runtime (specification
  11 §6.8.1a, "Service clients"; specification 48 RU-64) is a connection of the
  type `Rust service`, named after the service, with the role word `CLIENT`. Its
  state is the health of its heartbeat and its detail the age of its last
  heartbeat (`last heartbeat 0.4 s ago, every 0.5 s`); before its first
  heartbeat it is `Configured`, and no draft.
- A socket block of the running program (specification 49 §9; specification
  11 §6.8.1a, "Program socket blocks") is a connection of the type
  `TCP client`, `TCP server` or `UDP socket`, named after its instance path,
  with the role word `CLIENT`, `SERVER` or `PEER`. Its state is its link's, as a `Comm.Link` block
  reads it: `Connecting` while a client connects or a server waits for a
  client, which the runtime observes, so it is drawn solid in the neutral tone
  and needs no attention; `Connected`; `Error` while the link is `Failed`,
  which the issues list shows as a fault (§5.11); and `Disabled`. Its detail
  is its link's `Detail`. Once the program stops it reads `Stopped`, with the
  detail `the program stopped`. Its inspector shows the rows
  `Protocol`, `Role` and `State`, then `Link`, the link's name that a
  `Comm.Link` block takes (`tcp:Main.Logix.Client`), and `Last error` while
  the block has one, followed by `Cause`, its cause's name (`Refused`), and
  `What to check`, as specification 49 §7 gives them. Then come its link's
  counters (specification 49 §8 item 7): `Connections` and `Failures`;
  `Bytes`, what its connections carried each way, in the units of its
  `Detail` (`1.2 MB in, 380 kB out`); for a UDP socket `Dropped`, the
  datagrams it dropped; and `Last in` and `Last out`, when
  bytes last went each way, in UTC with microseconds
  (`2026-12-13T10:15:42.123456Z`), as the traffic gives a piece's time, once
  bytes went that way, each time under its label on the inspector's whole
  width, so that it is not broken. A stopped block keeps its rows: its
  latest error as the program's last scan left it, and its counters as the
  stop left them, with what its connections did after that scan. It is no
  draft, has no settings to edit, and offers no `Test` (specification 49
  §9).
- A socket block's inspector offers `Traffic`, which opens the block's
  traffic in the drawer (specification 49 §8 item 3). The drawer lists a row
  for each piece, oldest first: its time in UTC, `in` or `out`, its length,
  and its bytes in hexadecimal and as text; an event's row shows its time and
  its members. It reads the traffic that the block's runtime keeps when it
  opens and again on `Refresh`, through `trust-lsp.devicesTraffic` `read`
  (§5.15), from the control endpoint of the block's runtime with the token
  stored for it, or for the simulator from its own target, as `identify`
  reaches a runtime node. It says so when pieces were displaced before they
  were read, and shows the runtime's refusal, or why the runtime cannot be
  reached, in place of the list. `Save capture…` asks where to save the
  block's capture, offering the name that `name` answers in the open
  project's folder, saves it through `capture`, and shows the server's notice,
  which names the file and its length. While the language client's trace logs
  message parameters, the drawer shows the trace's refusal instead (§6.4).
- A socket block's inspector also offers `Diagnose`, which tests the block's
  link step by step (specification 49 §8 item 4) and shows the diagnosis in
  the drawer: a row for each step, with its name, `ok` or `failed`, its time
  and its result, as `trust-runtime ctl diagnose` prints them, then the
  sentence that names the cause. It asks the block's runtime through
  `trust-lsp.devicesCanvasAct` `diagnose` (§5.15), reached as `Traffic`
  reaches it. Until the answer comes, which takes up to the block's
  `Timeout`, the drawer says that it tests the link; `Diagnose again` tests it
  once more. The runtime's refusal, such as for a token without the Engineer
  role, or why the runtime cannot be reached, shows in place of the steps. The
  drawer shows the block's traffic or its diagnosis, one at a time, and closes
  when another node is selected.
- Devices and systems at the other end (external and shared systems, and
  EtherCAT SubDevices) are cards that show their name, what they present (for
  example `MQTT broker`), their status, and, when the runtime reports them, the
  last time they were seen and their response time. They can be dragged. A
  system's status is that of the link that names what it presents, and its
  last time seen and response time are those that the connection at the
  link's other end reports; a SubDevice shows its own health. A system's
  inspector is titled with its label: its reported name, whose leading
  protocol word becomes the protocol's product name (`modbus_tcp
  127.0.0.1:502` reads `Modbus TCP 127.0.0.1:502`), and for an ADS or OPC UA
  link what it presents. Its kind is `Shared system` or `External system`, and
  its rows are `Presents`, then `Address` and `Used by` (the names of the
  runtimes that use it) for a shared system or `Protocols` (the product names
  of the protocols that reach it) for an external one, each when known; then
  `State` in its link's tone, `Last seen` and `Response time` when the far
  connection reports them; and `Scope`, `external · configured on our side`.
- Links keep §5.7: dashed means not yet proven, a proven link is solid with the
  tone of its status, and an arrow shows the direction. A secure link shows a
  lock. Each link is labelled with its protocol, and its status and detail show
  on hover and keyboard focus: the status's word and the detail joined by
  ` — `, as `Degraded — Broker is slow.`, or the word alone without a detail,
  as a connection's hover shows its state and detail. The arrow points at the counterpart for
  `outbound` traffic and at the runtime's end for `inbound` traffic; a link of
  another direction, such as `publish_subscribe`, `observed`, or `policy`, has
  none.
- The connection inspector is titled with the connection's name and keeps the
  summaries of §5.4 and §5.8. It adds the connector rows `Connection`,
  `Health`, `Verification`, and `Signals` (§5.5) and, when reported, live
  values, last seen, and response time. Its live values are those its runtime
  reports, and for the simulator's simulated and loopback I/O the first twelve
  I/O values of the simulator. Summaries show a switch as `On` or `Off`, omit a
  field that its `visible_when` hides (§5.9), and show of a secret only whether
  it is set. `Test` stays visible but disabled, with its reason, while the
  connection's runtime does not answer; an OPC UA client with several
  connections offers one `Test` for each, naming it.
- The edit view keeps §5.4 and §5.9, shows advanced fields under an `Advanced`
  heading (not collapsed), and keeps an edit in progress through live refreshes
  (§5.3).
- The runtime discovery settings (enable, service name, advertise, interfaces,
  host group) are edited from the `Runtime discovery` connection of the
  runtime, like any other connection.
- An ADS connection offers `Test` and `Diagnose`; both run the ADS checks of
  the ADS Doctor in Rust (UDP identify, TCP 48898, route, and read state). The
  ADS browser shows the port suggestions (301 `I/O`, 501 `Motion`, 851
  `PLC runtime 1`, 852 `PLC runtime 2`) and its help text under
  `Advanced: browse another ADS port`, and the TwinCAT route help texts in the
  card of a port whose route is missing (§5.4).
- An OPC UA client connection is edited with all its fields, described by the
  Rust schema: endpoint URL, security policy and mode, authentication, user
  name, password, and certificate trust. `Edit credentials` opens this editor.
- The EtherCAT bus keeps all its fields (adapter, timeout, cycle warning, on
  error, modules, mock input frames, selected channels). A drive or terminal
  is added to a configured bus from its ESI file.
- Results of an action started in the panel appear in the pane that started
  it; a failure may also raise a notification (§5.2).

### 5.14 Add, Discover, issues, and the list

- `Edit` reveals `+` controls **at the position being extended**. A menu
  names that exact destination. Show only actions that work there, omitting
  unavailable items and empty groups. A single action may open its form directly.
  - At workspace level add a computer by address, connect an existing
    controller by address or USB, or install on a supported chip.
  - On this computer create a local runtime. On an added computer install a
    runtime there or attach one running there. The empty runtime slot stays
    inside that computer (§5.2). No host choice after choosing the host.
  - On a runtime show its applicable protocol groups (§5.9) and compatible
    simulation actions. Use the runtime's catalog or the matching offline
    project schema. Show protocol names before opening a form. No host,
    installation or unrelated setup actions in this menu.
  - On a connection, offer only additions supported by that connection.
    If no addition is available, omit the plus. Preserve existing inspection,
    browsing and configuration. Rust decides eligibility and validates the
    destination again on submission. A selection change, reordering or a
    removed device never redirects an operation to a different runtime.
- Configured connections show the protocol, their owner, destination and
  actual status. Distinguish configuration, active communication, lost
  communication and unknown status. Show reported traffic or values when
  available. A running program or an open control session alone cannot prove
  a protocol is exchanging data. Preserve §5.2 and §5.12 connection details.
- The form column keeps §5.4 and §5.9. `Save` writes to the runtime chosen in
  the form, and `Test` and `Apply to running runtime` act on that runtime.
- `Search for devices` runs one search (§2). Each device card shows every protocol found
  on it, its identity, its source and confidence labels, and when it was last
  seen, and offers what fits it: `Add`, `Adopt` for a runtime, `Browse tags`,
  `Identify` for a runtime, `Copy address`, and `Ignore` (the rules of the TwinCAT
  cards, of `Ignore` and of the remembered ticks are in §2). A card's warnings
  from the search are shown on it. `Compare with project` lists configured
  devices not found, found devices the project does not use, devices whose
  identity differs, and configured devices that were not compared (§2).
- The issues list (§5.11) is also reachable from the summary strip.
- `List` shows the same items as the canvas in one table: computers, runtimes,
  connections, and devices, with every field the canvas and inspector show plus
  the live values, last seen, response time, and identity. It is sortable and
  searchable; selecting a row opens the same inspector.

### 5.15 Where the panel's logic lives

The panel only draws. Rust returns, in one request, the whole graph with its
product labels, states, the actions each item allows with the reasons for the
disabled ones, the faults, and the summaries; every action is a Rust command.
The extension keeps no copy of these rules (AGENTS.md, "all logic is in Rust";
the owner's decision of 16 October 2026). This includes today's TypeScript
topology merging and identity (§5.6), health and status rules, the lifecycle
button rules of §5.1, form validation, the discovery and browse rules, and the
extension's own edits of `runtime.toml` and `ads.toml`.

The extension reaches that engine through five language-server commands, which
the language server advertises and the extension never registers:
`trust-lsp.devicesView` returns the whole panel, `trust-lsp.devicesAct`
performs one action a view offered, `trust-lsp.devicesBrowse` opens or
refreshes a browse pane, `trust-lsp.devicesSearch` runs the one search of §2
with the verb `start`, `status` or `cancel`, and `trust-lsp.devicesClose` ends
a panel's session and the searches it started. A session that stays idle for
ten minutes is closed.

Each command waits at most 25 ms for its own work. Slow work continues on a
thread of its own. It holds no lock that another command of the panel needs,
so the other commands answer meanwhile:

- A `devicesView` answers the panel's last projection at once and starts the
  next gather in the background. The first view of a session is the loading
  shell.
- A `devicesBrowse` answers the loading pane until its tree is read.
- A `devicesAct` whose action is not done within 25 ms answers `ok` true,
  `refresh` `soon`, and `pending` with three fields: `operation` (such as
  `op-7`), `pane` (the pane that started the action, §5.13) and `text`. The
  `text` is `Starting…` for a managed Start, `Stopping…` for a managed Stop,
  and `Working…` for any other action.
- A `devicesSearch` with origin `runtime` waits at most 25 ms for that runtime.
  If the runtime has not answered, the answer is the error `runtime_pending`,
  and the panel asks again. The request asked again, with the same verb and
  body, is not sent to the runtime a second time: it waits at most 25 ms for
  the answer of the request already sent, and takes that answer once it has
  come. A Start therefore starts one search in the runtime however long the
  runtime takes to answer. An answer that comes later is still kept, so that
  `devicesClose` cancels a search the runtime started.

The final reply of a pending action arrives once, in `operations_done` of a
later `devicesView` reply, with the fields of an on-time reply: `notice` (absent
when the action reported none), `effects`, `close_pane`, `refresh` and `form`
(set by `form.open`, and by a connection form's `Apply to running runtime`,
Enable and Disable, which open the form again on what the runtime stored, §5.9).
The view that delivers it applies `refresh`: `now` makes that reply's
`next_refresh_ms` 0 and starts a gather of the new state as soon as none is
running; `soon` caps `next_refresh_ms` at 500 ms; `none` changes nothing. A
result is never delivered twice.

Today's canvas (`editors/vscode/src/networkCanvas`), which the redesigned panel
replaces, reaches the same rules through two more commands (26 October 2026);
the canvas only gathers the runtimes' answers, draws Rust's answer and shows its
notices:

- `trust-lsp.devicesTopology` takes one round of answers: the open project's
  configuration (`trust-runtime comm topology`), the runtime that serves the
  canvas's live data with its `fleet.topology`, `connectors.status` and
  `status` answers (a run target that does not answer, with its probe alone,
  so that the project's runtime reads `Unknown` or `Authentication failed` as
  the panel's does, never `Stopped`), every other configured runtime with its
  probe result as
  `trust-lsp.runTargets` reports it (`status` and `auth_failure_kind`, which
  Rust reads as the probe of §5.1) and its answers, the
  endpoint of the extension's own simulator while it serves the live data, the
  run mode, the search, and the candidates of the last search; and the
  extension's own facts: the simulator's lifecycle (running, starting, whether
  it reports I/O values, and the speed words of its latest status read,
  specification 35 B9.2), the last start or Connect failure, the catalog
  (`comm.schema`) and `comm.capabilities` of the runtime that serves the live
  data, the managed runtimes with their state, the session (the attached
  endpoint and the selected run target), the add flow (its step, the
  protocol of the open form, whether a first device was asked for, and the
  form's last result), and its clock, against which a system's last time seen
  is worded (§5.13), so that nothing in the merge reads a clock. The canvas asks each time it draws, so it draws the
  latest facts. The answer is the project's own runtime merged with its
  configuration (§5.6), and the graph the canvas draws, by the merge of §5.6:
  the drawn simulator while nothing reports the project's runtime (also beside
  other configured runtimes) with the catalog's local connections, the
  project's configured runtime standing for the simulator in simulate mode, the
  managed runtimes on this computer and the session's marks (§5.1, §6.5); a
  failed Connect on the runtime it was for (§5.1); on the drawn simulator, the
  draft of the open add form and the first device asked for; each computer's
  heading (a chip's by its model, §5.12), detail and reachability, and its
  reachability word with its tone, its look, its kind and its inspector's rows
  as the panel words them (§5.12); each container's kind and rows (§5.12);
  each runtime's product name, rolled-up
  health, control endpoint, managed state and whether `Identify` can be asked
  (§5.12), and its state word with the word's tone, whether its dot pulses and
  its look, which the canvas draws as the panel's card does (only a running
  runtime is green and pulses, and a state that nothing proves is dashed), and
  its inspector's rows as the panel words them
  (§5.12): state and detail, run target, mode, address, connections count and
  container, each when it applies, the simulator's mode naming its speed words
  while it runs (`Simulation ×10`, specification 35 B9.2). The state comes from
  the runtime's `status` answer, as the panel's does: its health `connected`
  says only that the runtime answered `fleet.topology` without a fault, so a
  runtime whose program is stopped reads `Stopped` and one held at a
  breakpoint `Paused` (§5.5); each connection's product name, health, whether it needs attention,
  whether the search dims it, the target its browse pane opens with, an ADS
  client's summary (§5.13), and for any other connection the summary that the
  panel's inspector shows: the summary of its settings when the catalog
  describes its protocol (§5.2), else its protocol, role and state, also while
  the canvas holds no catalog (§5.13), the word of its status pill (`DRAFT` for a
  draft and `Disabled` for a disabled connection, else its health's product
  word, §5.13), its role word and the word its inspector's kind writes (§5.13),
  and its hover text; each node's hover card, as the panel's hover card of the
  item words it; the links, each with its hover text as the panel words it
  (§5.7, §5.13) and the end its arrow points at by its direction (§5.7); the
  add flow's draft connection, worded as a draft (§5.13); the shared and external
  systems, each with its label, what it presents, its kind and its inspector's
  rows as the panel's card of the system words them (§5.13); the faults, one for a blocking start or Connect failure and one for
  the form's refused result, which belongs to the form and is hidden while the
  user edits it (§5.9); the banner and the summary. It also answers, for each result of
  the last search, whether a configured ADS connection already serves it, which
  of its tags are imported, and why it can no longer be added (§2); and the
  add picker's groups of the catalog, grouped and worded as the add dialog
  groups them (§5.9), a catalog that predates the picker's words taking them
  from the tool's own as in §5.14, and none while the canvas holds no catalog.
  The canvas draws its Simulation group (specification 47 §3) before them; the
  pane's own words, its title, the toggle of the advanced groups and its empty
  states, are its presentation, which goes with the canvas when the redesigned
  panel replaces it.
- `trust-lsp.devicesCanvasAct` performs one action: `comm_apply`, `comm_test`
  and `comm_save` (a form applied or tested at the runtime that serves the live
  data, or saved into the project's files, its values converted by their
  fields' schema types, §5.9; a save answers, as `node_id`, the node that draws
  the saved connection under the runtime it saved to, which the canvas
  selects), `ads_add_device`, `ads_tags_add`, `ads_tags_import` and
  `ads_tag_remove` (§5.4 and §5.8), `ads_port` (§5.4), `expose`,
  `ethercat_channels` and `opcua_add` (§5.8), `add_host` (§5.2), `identify`
  (a runtime node's `Identify`, §5.12, through the node's control endpoint or,
  for the simulator, the simulator's own), `diagnose` (a socket block's
  `Diagnose`, §5.13, through its runtime's control endpoint, or the
  simulator's own: `comm.diagnose`'s steps, each with its `step`, `outcome`,
  `time`, `result` and `ok`, the `cause`, and `ok`, whether no step failed; or
  the `error` in their place; it waits for the answer as long as
  `trust-runtime ctl diagnose` does), `browse_request` (the
  `comm.browse_symbols` request that a browse pane sends: its protocol and kind,
  then the target that the pane opened with, when it has one, and the name of
  the connection that the target names, or for an EtherCAT pane the bus's
  `io.toml` instance; or why it sends none, §5.8), `browse_error` (the recovery of a failed browse, §5.4 and §11.2), and `discover_label` and `discover_failure`
  (a search's progress label and the text of a search that failed at the
  selected runtime, §2). Its reply says whether the action changed anything,
  the notice to show (its tone, detail, whether it waits for the user, and the
  actions it offers), whether the canvas reads its data again, the generated
  documents to open (§5.4), and the action's own result for the pane that
  asked.
- `trust-lsp.devicesTraffic` reads a socket block's traffic (specification 49
  §8 item 3) from the runtime that `runtime` names, through its control
  endpoint with the token stored for it, as `identify` reaches a runtime node.
  Its `action` is one of:
  - `read`, with the block's `link` and, to follow the traffic as it comes,
    `after`: the traffic that follows, read part by part from `comm.traffic`
    until a part holds no piece or 16 parts were read, which is what a
    computer keeps of one block (4,096 pieces or 64 KiB, in parts of at most
    256 pieces or 4 KiB), so that traffic that keeps coming never holds the
    read. It answers `rows`, oldest first; `next`, the last part's, which the
    next `read` passes as `after`; and `lost`, whether pieces were displaced
    before they were read. A row has the piece's
    number (`seq`) and its `time` in UTC with microseconds
    (`2026-12-13T10:15:42.123456Z`). For bytes it then has their `cycle`, their
    `direction` (`in` or `out`), their `length`, `hex`, two digits a byte
    separated by spaces, and `text`, a byte outside printable ASCII as `.`. For
    an event it has the event's members as the runtime gives them (`event`).
    These are the columns that `trust-runtime ctl traffic` prints.
  - `capture`, with the block's `link` and the `file` that the user chose, an
    absolute path. The runtime takes the traffic kept at that moment as a
    pcapng file; the server reads it part by part, checks each part's CRC-32
    and the file's length and SHA-256, writes it to `file`, and answers `file`,
    its length as `bytes`, its `sha256`, and the `notice` that Devices &
    Connections shows (`Saved the traffic of tcp:Main.Scale to
    /home/user/traffic-20261213T101542Z.pcapng, 1234 bytes.`). The capture's
    bytes therefore never cross the language server's channel.
  - `name`: the name a capture's file has by default,
    `traffic-<UTC date and time>.pcapng` (`traffic-20261213T101542Z.pcapng`),
    as `trust-runtime ctl traffic --pcapng` names it.

  A runtime that cannot be reached, a request that the runtime refuses, such as
  `no traffic for 'tcp:Main.Gone': no TCP or UDP block has this link`, and a
  capture that does not check or cannot be written are its answer's error,
  with the runtime's or the server's text.
- The canvas's local connections follow §5.7 (a simulated connection is titled
  `Simulated I/O`, also the first device) and §5.5 (the search dims a local
  connection and keeps its health), and an ADS client's summary reads its
  runtime's own state, so a configured client of a running runtime is never
  called stopped (26 October 2026: the canvas used to relabel a local connection
  that the search did not match, draw a start failure twice, and mark the
  simulator for a failed Connect to another runtime).
- The fleet view gives each runtime node its controls, the primary one first:
  the simulator and a managed runtime are started and stopped by their health
  (`Starting…`/`Updating…` while pending, a disabled Start while a managed
  runtime's state is unknown). For external controllers the inspector shows
  Connect or Disconnect from the window connection. It takes its program
  controls from the same Rust decision as the sidebar (§5.1 and §6.1).
  A stopped program on a `keeps_control` runtime can be started again.
  The panel cannot terminate a remote process. Connect needs a control
  endpoint. A Connect refused for a
  missing or rejected token (told by its code) makes `Set auth token` the
  primary control with Connect kept as the retry, every node offers `Set as
  run target` and `Settings`, and `Logs` exists for the simulator and managed
  runtimes. Each runtime node also says whether a search can start from it:
  from a runtime that runs or that the extension is attached to, else
  `Start or connect <name> before scanning from it.` Each result of the last
  search names the runtime a found device is added to (the runtime that found
  it while it is drawn, else the first runtime drawn, none when that runtime is
  gone) and, for a found runtime that announced a control endpoint, the host
  the canvas adds (its label, else its name). The webview lays the controls out
  and shows these answers (26 October 2026).

### 5.16 Nothing is lost

Every piece of information and every action of the panel before this redesign
keeps a place in it. The table below names each family and its new place; the
item-by-item mapping of the four inventories of 16 October 2026 (1,403 items,
with file and line evidence) is kept with the release evidence, and a VS Code
test checks each family.

| Before the redesign | In the redesigned panel |
|---|---|
| Panel title, loading texts, the open command, sidebar entry points | Unchanged (§1.1, §5.1) |
| `truST` wordmark in the header | The project name and its project list (§5.11) |
| Search and `Clear search` | Toolbar search over more kinds of items (§5.11) |
| Filter panel: protocol choices, `Show all`, hidden counts and hidden issues | Toolbar `Filter`, unchanged contents |
| Field-issue pill and fault pill (only the first fault's text) | Issues button and a list of every fault (§5.11) |
| Search, manual additions and Edit slots | `Search for devices`, preview cards and contextual `+` in Edit (§5.14) |
| Banner: `Start simulator`, `Stop simulator`, `Retry`, `Open logs`, topology errors | Unchanged (§5.10, §5.11) |
| Summary chip with host, runtime and endpoint counts | Summary strip with these and the running, fault and warning counts |
| Zoom, fit, pan, dragged positions | Unchanged; `Focus` zooms to the item; positions persist |
| Host card: headline, reachability, hover card; host inspector | Computer frame and inspector, with the computer's facts (§5.12) |
| Container frame or chip, and its inspector | Unchanged |
| Runtime card: name, state, `Run target`, container chip, empty hint, hover card | Runtime card with cycle time and address (§5.12) |
| Runtime inspector: state, run target, mode, connections, lifecycle and secondary actions | The same, with `Live Values`, `Debug`, `Deploy`, facts, chip, components, events (§5.12) |
| Endpoint tile: protocol, status, role, `DRAFT`, `Disabled`, EtherCAT SubDevices, connector hover card | Connection pill with its own name; SubDevices as device cards; connector rows also in the inspector (§5.13) |
| External system card and inspector | Device card with live information (§5.13) |
| Mesh fabric bus | Unchanged |
| Links: lanes, colours, dashed when unproven, arrows, hover detail | The same, with a protocol label and a lock when secure (§5.13) |
| Endpoint inspector: summaries, server endpoint, clients, verification, fields, `Test`, browse, `Focus` | The same, titled with the connection's name (§5.13) |
| ADS client view | The same, with `Test` and `Diagnose` (§5.13) |
| Edit view: fields, `Save`/`Enable`, `Cancel`, `Test`, `Disable`, `Remove` with its confirmation, `Apply to running runtime` | The same; advanced fields under `Advanced` (§5.13) |
| Add picker: groups, entries, badges, purposes, the advanced toggle | Add dialog with `Runtimes`, found devices and quick starts (§5.9, §5.14) |
| Add form: protocol, purpose, fields, result, `Save`, `Cancel`, `Test`, `Apply to running runtime` | Form column; `Save` writes to the runtime chosen in it (§5.14) |
| Computers, runtime creation, installation and existing controllers | Search cards, workspace additions and actions on each host (§5.2, §5.14) |
| Discover: scan types, address or subnet, `Scan from`, ADS ports setting, progress, results and their actions | One search with progress per source (§2) and device cards (§5.14) |
| Browse panes: OPC UA nodes, EtherCAT channels, `Choose globals`, ADS tags per port | Unchanged, with the ADS port suggestions and route help (§5.13) |
| Notifications about actions started in the panel | Results in the pane that started the action (§5.13) |
| Data that reached the extension but was never shown: cycle time, computer facts, live values, last seen, response time, the secure flag, access rights, service states, the quick-start templates | Shown (§5.12 to §5.14) |
| Rules computed in the extension: topology merge and identity, health, button rules, validation, discovery rules, file edits | Rust (§5.15) |

## 6. Sidebar actions, Compile, update, and authentication

### 6.1 The controller bar

The sidebar's controller bar controls the selected target (§5.1, §6.9). It is the same bar, with
the same controls in the same places and the same words, for every target: the Simulator, a
runtime that the extension launches (managed), and a runtime that it does not launch, such as
trust-runtime on this or another computer, a chip or a WebAssembly host. Only what a control does
and whether it is available depends on the target. The engineering tools of the PLC vendors work
this way: one online command set acts on one selected controller, whether simulated or real.
CODESYS: "Online actions apply only to the active application." and "The list box displays the
active application with its device path."
(https://content.helpme-codesys.com/en/CODESYS%20Development%20System/_cds_cmd_set_active_application.html,
https://content.helpme-codesys.com/en/CODESYS%20Development%20System/_cds_cmd_active_app_selector.html);
TwinCAT: "Drop-down list for selecting the active PLC project."
(https://infosys.beckhoff.com/content/1033/tc3_userinterface/3907516043.html); TIA Portal: "Select
the "Go online" command in the "Online" menu." and "The "Select device for opening the online
connection" dialog opens with a table of all available devices."
(https://docs.tia.siemens.cloud/r/en-us/v20/using-online-and-diagnostics-functions/connecting-devices-online/connecting-online-with-several-devices).

The bar, from top to bottom, in the layout that the owner approved on 13 and 14 December 2026:
one toolbar drawn like VS Code's own debug toolbar ("vscodes built in debug buttons looks much
nicer"), and the connection beside the target ("is it not more logical that you select in your
drop down and then you connect to the right of it with a small button (square button?)"):

1. **Target**: the picker of §5.1, one line with the selected target's name, and to its right a
   square connection button for a runtime that the extension does not launch: `Connect`, with
   the Codicon `debug-disconnect` (separated plugs, blue), or `Disconnect`, with
   `debug-connected` (joined plugs, green). These Codicons mean the connection and nothing else.
   The Simulator and a managed runtime have no connection button, and the picker takes the width.
   The picker's tooltip says where the target runs, in words: `on this computer` for the
   Simulator, a managed runtime and a runtime at a loopback or local socket endpoint; the host and
   port of any other TCP endpoint; `on serial port <port>` for a chip on a serial port. A socket
   path is never shown. For the project's own runtime the resource that its `status` names comes
   first: `RESOURCE · on this computer`.
2. **Status line**: a dot and the state in words, those of the table below. For a runtime that
   the extension does not launch it says whether the window is connected: `Disconnected` before
   Connect, and `Connected · <state>` after it, such as `Connected · Running`, with
   `Connected · Empty` for a runtime without a program; a runtime known not to answer keeps its
   own words (`Not reachable`). Its dot is grey before Connect, green while the window is
   connected, whatever its program does, and red while its program faulted or it does not answer
   (owner, 14 December 2026: the approved bar). Any other target shows the state alone, with a dot
   of the state's colour: green running, amber paused, red faulted, neutral otherwise. The status
   bar keeps the state's own words and colour (§6.9). At its end, `Debugger attached` while a debug
   session of the extension is attached to the target, or the Codicon `debug-pause` and
   `Breakpoint`, in amber, while the runtime reports that a breakpoint holds the program
   (`debug_hold` `breakpoint`); the state then reads `Paused`. A pause or a step of the debugger
   also holds the program and is no breakpoint: it keeps `Debugger attached`.
3. **Toolbar**: one bordered row of transparent icon buttons, with a click area of at least 32 px
   square, a hover highlight and a visible keyboard focus, in the theme's debug colours; no
   control is a filled button. From left to right:
   - `Compile` (§6.2): the Codicon `tools` before the first compile, `check` (green) when it
     passed, `warning` when the source changed since and `error` when it failed;
   - the run place: `Start` (`debug-start`, green) while the program does not run, `Resume`
     (`debug-continue`) while it is paused, and `Stop` (`debug-stop`, red) while it runs, is
     held by the debugger, starts, stops or faulted;
   - `Debug` (`debug-alt`, blue), and while the extension's debug session runs, `End Debug` in the
     same place (`bug`, highlighted);
   - after a separator, the transfer place with its label: `Download` (`cloud-download`) while
     the program does not run, and `Online Change` (`edit-code`) while it runs, is paused, held
     or faulted. Where the label would be cut, the place shows its Codicon alone.

   The language server names the control that each place shows (`run`, `transfer`).
4. **Simulation speed** (§6.7): `Simulation speed` and the speed, such as `1×`, `5×`, or
   `3.2× of 5×` while the runtime falls behind, as a button that changes it, or the speed and why
   it cannot change now (`1× · Paused`). A runtime that the extension does not launch shows the
   row in every state (owner, 14 December 2026: the speed control is there for external
   runtimes), with the step that makes its speed changeable: `Connect first` before Connect,
   `Download first` without a program, `Start first` while the program is stopped, `Paused`,
   `Faulted` or `Not running` while it does not run, `Real time only` while its clock or its I/O
   is real (`simulation_enabled` or `simulated` false), `Speed unavailable` while it reports no
   speed from 1 to 100, and `Engineer access required` while the connection's role may not set
   it. The Simulator always shows the row, and a runtime that the extension launches while its
   `status` reports `simulation_enabled` (specification 46 §6.1); either's speed changes at any
   time, and while it does not run the row shows the speed that the project saves.
5. **Attention line**: one line, only while the target needs attention (below). The usual next
   step is not repeated there: the speed row says what to do first, and every disabled control
   says why in its tooltip, as in the approved bar.

Every control has its label as its tooltip and accessible name. A place keeps its position in
every state: a control that is not available is shown disabled, with its reason in its tooltip
(`<label> — <reason>`) and as its accessible description. At 245 px or less the toolbar keeps its
places and their height, and the status line and the attention line keep their words. The
language server decides, for the selected target and its state, each control's label, whether it
is available, its reason, the confirmation it asks, the request it sends, the status words and the
attention line (`trust-lsp.runTargets`, `controller`); the extension draws its answer and
forwards the user's choice. Devices & Connections' runtime inspector (§5.12) names the actions it
offers with the same words.

**Shared controller state.** The active inspector opened by
`trust-lsp.networkCanvas.open`, the sidebar, Live Values, HMI Live and
the status bar refer to the same selected controller. Reachability, selection,
connection, program state and debugger attachment are separate facts.
For the same endpoint and controller ID, both control surfaces report the
same connection even without a debugger. The inspector shows both program
controls for an external runtime that reports `keeps_control`. Until connected
they are disabled. Once connected, Start or Resume and Stop use the bar's
permissions, reasons, confirmation and recheck. The language server compares
the inspector's original selection with the current selection before preparing
the action and again after preparation and any confirmation. A changed target invalidates
the pending choice. Reconnecting to the same controller invalidates any
choice from the previous connection. Disconnect ends only the matching connection and its
debug session. End Debug leaves the connection and PLC state intact.

**Command acknowledgement.** Acceptance of a queued request does not prove a
state transition. For program Start or Stop, show `Starting…` or `Stopping…`
until status from that controller confirms the transition. On a fault or
loss of connection show the observed fault or connection loss. A stale
refresh cannot clear the pending state or apply it to a different target.
Never report the program started or stopped from acknowledgement alone.
After a lost or malformed reply, keep the transition pending and read
status without resending the command. The last state before the command
cannot authorize a second send. An explicit refusal ends the pending
transition immediately.

**Checking the installed program.** The controller bar and Devices &
Connections use the same rule for `program.active` (specification 34 §11.2).
A valid answer reports an empty store or identifies the installed program
by sequence and full SHA-256. A timeout, malformed answer or refusal
disables Start, Download and Online Change until a successful read.
The reason is `Cannot verify the installed program. Check the connection and try again.`
The check also applies when the action reads the target again. A failed
lookup must not prevent Stop or substitute a different controller.
If the runtime explicitly reports that the lookup is unsupported, the
existing controls remain available according to its status and permissions.
An unsupported lookup is distinct from an empty store.

**A runtime that the extension does not launch.** The extension owns only its session. Current
truST runtimes report `program_control` `keeps_control` and stay reachable
when stopped (§5.1 and specification 34 STATE-08). A legacy runtime with
`process` or no such field retains the process protections of §5.1.

- `Connect` checks the endpoint, authenticates with the endpoint's credential (§6.4) and reads
  the runtime's `status` and `program.active`. It starts, stops, changes and attaches nothing: a
  connection is not a debug session, and the program keeps running or stays stopped as it was. The
  connection keeps the credential that Connect authenticated with for its later requests, and
  never gives it back to the extension. A failed Connect shows its reason and remedy (§5.1): the
  bar's message line reads `Could not connect to <target>: <reason>`, followed by `Open Devices &
  Connections to start or diagnose this runtime.` when the remedy is `openDevices`, and the notice
  offers the remedy's action. A
  runtime that a debug session of this window is attached to, from any surface, is connected as
  after Connect, with the session's credential, and stays connected when the session ends.
  `Disconnect` ends the connection, and the debug session attached to the runtime, and changes
  nothing on the runtime; Devices & Connections' Disconnect of a runtime ends this window's
  connection to it as well. A connection is lost when the
  runtime stops answering or answers with another `runtime_id`; the bar then clears what it showed
  and offers `Connect` again.
- `Start` starts the installed program with a warm restart (`restart`, mode `warm`, §5.1): the
  RETAIN variables keep their values and every other variable takes its initial value, as a power
  cycle starts it. While the program is paused and no debug session of the extension holds it,
  the same place offers `Resume` (`resume`), which continues it with all its values, as CODESYS's
  Start continues a halted application. While the extension's debug session holds the program,
  `Resume` is disabled: VS Code's debug toolbar continues it.
- `Stop` stops the program (`shutdown`): its outputs take their stop state (specification 34
  STATE-02), the retained values are saved, and the runtime stays connected. Stop asks for
  confirmation, naming the target and that its outputs take their stop state.
- `Restart`, in the language server's answer, offers `Warm restart` and `Cold restart`
  (`restart`, mode `warm` or `cold`). The toolbar keeps the places that the owner approved, and
  the side panel's title menu (More Actions) holds the two restarts as `Warm Restart` and
  `Cold Restart`, hidden from the Command Palette as §1.2 asks: CODESYS has Reset Warm and Reset
  Cold in its Online menu, and TwinCAT 3 has Reset cold in its PLC menu, each after a question
  (`docs/PRODUCT_DECISIONS.md`, 17 December 2026). Both are disabled while Restart is not
  available. Restart keeps its two restarts then,
  each disabled with Restart's reason, so that a restart chosen when the target can no longer be
  restarted says why under the bar. Its restarts are confirmed with what they reset: a warm
  restart gives every variable but RETAIN its initial value, a cold restart every variable,
  RETAIN included. They are the restarts of IEC 61131-3 Ed.3
  §6.5.6.1 and correspond to CODESYS's "Reset Warm: All variables are reset, except RETAIN and
  PERSISTENT variables. Reset Cold: All variables are reset, except PERSISTENT variables."
  (https://content.helpme-codesys.com/en/CODESYS%20Development%20System/_cds_reset_application.html),
  with the program started again. When the runtime accepts the request, the bar says
  `Warm restart queued.` or `Cold restart queued.` A debugger hold delays the restart until
  the held scan finishes (specification 11 §6.9). There is no Reset Origin: no runtime request
  removes the installed program.
- `Download` installs the saved project's program while the program is stopped, and
  `Online Change` changes the running program at a cycle boundary without stopping it
  (specification 34 §11.2 and §11.3). Both confirm the target and the project first, with
  `Download project <project> to <target>? It replaces the installed program, and the program
  stays stopped.` and `Change the running program on <target> to project <project>? The change
  takes effect between two cycles, without a stop.`; the Online Change of a faulted program adds
  `The change also clears the fault and runs the changed program.` (specification 34 §11.3).
  While editors of the project hold unsaved changes, both add `<n> files have unsaved changes;
  the saved files are built.` (`1 file has …` for one). Then the language server builds the saved
  project with the extension's `trust-runtime` for the platform that the target's `status`
  reports (the rule of the web IDE's deployment, specification 11), reads the target again, and
  sends the build once; a cancelled confirmation, a failed build, which names its first error,
  and a target that changed during the build send nothing. The comparison
  includes the install sequence and complete program SHA-256 from
  `program.active`, both for a connected controller and for Online Change
  on a running managed controller. A plain project folder always reports
  sequence zero, so the sequence alone cannot identify its program.
  A Download is verified with
  `program.active` and leaves the program stopped. A runtime with a program store installs an
  applied Online Change (specification 34 §11.3), and its message names the program as a
  Download's does: `Online Change applied: installed program #<n> (<the first 12 hexadecimal
  digits of its SHA-256>). A Start after a Stop runs it.` A runtime that holds the change in
  memory, such as a chip, says so: `Online Change applied. The changed program runs until the
  program stops; Start then runs the installed program.`; and one whose store refused the program
  names its reason: `Online Change applied, but the runtime could not install it: <reason>. The
  changed program runs until the program stops; Start then runs the program installed before.`
  A failed Download or
  Online Change names the runtime's refusal (`Online Change failed: <reason>`) and frees its
  upload; a failed Online Change keeps the program that runs, and the extension never falls back
  to Stop and Download.
- `Debug` attaches a debug session to the running, paused or faulted program, through the
  connection; `End Debug` ends that session and keeps the connection and the program's state.
  With VS Code's default settings, the editor gutter and Toggle Breakpoint (F9) set and clear
  Structured Text breakpoints, including after attach (specification 13, Breakpoints). The
  extension declares `structured-text` in `contributes.breakpoints`.

| State (status words) | Start | Stop | Restart | Download | Online Change | Debug |
| --- | --- | --- | --- | --- | --- | --- |
| `Not connected` | disabled | disabled | disabled | disabled | disabled | disabled |
| `No program` (stopped, nothing installed) | disabled | disabled | disabled | Download | disabled | disabled |
| `Stopped` | Start | disabled | Restart | Download | disabled | disabled |
| `Running` | disabled | Stop | Restart | disabled | Online Change | Debug |
| `Paused` | Resume | Stop | Restart | disabled | Online Change | Debug |
| `Paused in the debugger` (a hold: breakpoint, step or the debugger's pause) | disabled | Stop | Restart | disabled | disabled | Debug or End Debug |
| `Faulted` | disabled | Stop | Restart | disabled | Online Change | Debug |
| `Starting…`, `Stopping…`, `Status unavailable` | disabled | disabled | disabled | disabled | disabled | disabled |

A runtime that the extension knows does not answer, because its probe in this refresh failed or
because it is the project's own runtime and trust-runtime reports it not running (§5.1), shows
`Not reachable` or `Not running` with a red dot instead of `Not connected`; its `Connect` is
disabled with the reason of §5.1, and the attention line repeats it. A runtime that is connected is
read, whatever an earlier probe said.

A Simulator whose last start failed, from any surface, stays `Stopped` with a red dot, and the
attention line says `Could not start: <reason>`, with the lifecycle's reason, until the next
`Start` clears it. A red state's attention line is drawn in red.

A control that the table makes available is still disabled when the connection's role does not
allow its request, as the runtime's operation registry states (specification 11 §6.9): its reason
names the role needed and the connection's role. `Debug` and `Resume` are disabled while the
runtime keeps debugging disabled. Before it sends a request the language server reads the target's
state again; when the target, its `runtime_id` or its state changed since the bar was drawn, it
sends nothing and says so. One request runs at a time, and one request to a runtime, from the bar
or from Devices & Connections (§5.1): another waits for nothing and is refused with `Another
request to this runtime is still running.` A reply that is lost is reconciled by reading the
state, never by sending the request again.

**The Simulator and a managed runtime.** The extension owns their processes, so they have no
`Connect`: `Start` compiles the saved project and launches the process with its program (§6.5),
and `Stop` ends the process. `Restart` sends its request to the running process's control endpoint
(§6.8). `Download` is disabled with `Start runs the saved project.`, since every Start runs the
newest build. The Simulator's `Online Change` is the update of §6.3; a managed runtime's is the
Online Change above. Their Stop asks no confirmation: it ends a process that the extension
started on this computer. The Simulator always runs under the debugger: its `Debug` launches it as
`Start` does, and while it runs `Debug` is disabled with `The Simulator runs under the debugger.`
A managed runtime's `Debug` attaches a debug session to it, as a connected runtime's does.

**Stop and status updates.** Once Start owns a running session, the toolbar
keeps Stop available for that session, including during a slow status read,
a debugger hold or a transient error. Stop addresses the exact session that
Start launched. It does not wait behind a background poll, terminate another
session or wait for other sessions to end. A changed target invalidates a
pending action. An external controller keeps its normal authorization,
identity recheck and confirmation before stopping the program.

The extension forwards launch, session, I/O and termination events in order to
`trust-lsp.runTargets` with the `simulatorLifecycle` action. Rust decides which
session owns the Simulator, whether a pending launch is still current, and
which session a Stop may end. The extension holds the VS Code session handles
and carries out the returned operation. These decisions require no runtime
read. A pending launch, I/O operation or status refresh cannot hold up the
delivery of a Stop event.

A background refresh cannot replace a pending lifecycle update or overwrite
a newer state. A failed read reports the error and retries on the next tick
while the target remains active. A stopped session stays stopped until the
next launch. While the program runs the editor shows its values regardless of
whether the target uses a debug session. On a debugger stop the paused frame
supplies them instead (specification 14 §7.1.3). The toolbar layout is unchanged.

**Attention line.** A runtime known not to answer: its reason, such as `Not reachable — open
Devices & Connections to start or diagnose this runtime.`; a Simulator whose last start failed:
`Could not start: <reason>`; `Faulted`: `The program faulted: <fault>. Stop it, or restart it.`,
with the `fault` that `status` reports; a main action that a compile error holds back: its reason.
A connected runtime that keeps debugging disabled adds `Debugging is disabled on this runtime.`
Otherwise the line is empty. The outcome of an action, such as a request that the runtime
refuses for a hung scan thread (specification 11 §6.6), takes its place until the next action or
refresh.

- The status bar is passive, follows the shared target selection, reveals the sidebar, and shows a
  neutral no-project state. It MUST NOT provide a second lifecycle action, and editor-title menus
  MUST NOT provide Run/Stop lifecycle controls.
- Compile state uses icon plus semantic tone: clean is check/neutral/outline, dirty is warning, and
  failure is error/danger. Clean diagnostics MUST NOT claim `Build OK`, `Build succeeded`, or
  equivalent.
- No control of the bar is filled (owner, 16 December 2026: no big blue buttons):
  every control is a transparent Codicon button in the toolbar's border, as item 3 says. All
  controls use Codicons rather than emoji or text glyphs.
- Live Values MUST NOT retain a compile-diagnostics card or synthetic `No compile run yet` state.
  It has no compile card at all: Compile is the sidebar's action, and its result goes to Problems
  and the sidebar.

### 6.2 Compile and project identity

- `Compile` is a fixed sidebar action and palette escape hatch invoking
  `trust-lsp.checkProgram`; it is not nested in a retired Project menu.
- Compile checks the project of the nearest folder at or above the active file
  that holds `trust-lsp.toml`; without one, the workspace folder of the active
  file; without an active file, the first workspace folder. The language server
  chooses it (`trust-lsp.projectRoot`).
- A workspace is an open truST project when the language server reads its
  `trust-lsp.toml` as it loads a project (`trust-lsp.manifestCheck`). A
  manifest it cannot read, such as one with an unclosed table header or a
  value of the wrong kind (`include_paths = "src"` under `[project]`), shows
  `Project needs repair`, with the line the server could not read; valid TOML
  such as `[ project ]` or a quoted key is readable.
- Success is `Compile passed — N source(s), no errors.` Failure is
  `Compile failed — N error(s), M warning(s).` Correct singular/plural and the
  effective diagnostic totals are required.
- The project name is a non-interactive identity row with the open-folder
  Codicon, `Current truST project` help, visible 600-weight name, and theme
  roles. Project switching MUST NOT hide behind that label.
- The truST view title exposes Settings as its sole visible navigation icon;
  `New diagram` remains in overflow.
- Native Settings are titled `truST`; keys use `trust.*`, not `trust-lsp.*`,
  and every title uses product language. Executable-path titles are
  `Runtime executable path`, `Debug adapter path`, and `Test runner path`.

### 6.3 The Simulator's Online Change

- The Simulator's `Online Change` (§6.1) is available while the Simulator runs
  and a saved Structured Text change exists; otherwise it is disabled with
  `Start the Simulator first.` or `There is no saved change to apply.`
- It invokes `trust-lsp.debug.reload`, publishes compact success/failure,
  summarizes Problems-oriented compiler failures rather than raw paths, clears
  pending state only after success, and leaves retry visible after failure.
- The debug adapter answers a failed `stReload` with that summary, and the
  extension shows it as it is: `Compile failed — N error(s). Open Problems,
  then try again.` when N lines of the build's error name a source file
  (`<name>.st:` or `<name>.pou:`), or when the project's Rust crate does not
  compile with N errors, which Problems shows (§6.10); else the error's first line that is not
  blank, a line longer than 160 characters cut to its first 157 and `...`;
  `Update did not report a reason.` for an error without such a line.
- The language-model reload tool inspects the structured command result and
  reports `Failed to update running simulation:` when `ok=false`; invocation
  alone is not success.

### 6.4 Runtime authentication

- Token reads use the per-endpoint SecretStorage-backed API. A nonblank secure
  value wins; when absent or blank, a trimmed nonblank
  `trust.runtime.authTokenFallback` MAY be used.
- Runtime-target, lifecycle, and Live Values code MUST NOT directly read a raw
  plaintext token setting.
- Managed-runtime token import reads the runtime project's `runtime.toml` and
  imports the value to SecretStorage before attach, never to plaintext
  settings.
- No output channel of the extension shows a credential. The "truST Debug"
  channel names a debug session by its name, type and request, and a Debug
  Adapter Protocol message by its kind, command or event, sequence number,
  success and error text, never a configuration or a message's arguments or
  body (28 November 2026: every attach session wrote its `authToken` there,
  in the attach request that the channel logged in full).
- The retired `trust-lsp.runtime.controlAuthToken` key is not contributed.
  The fallback key remains only with UI text that explicitly says legacy,
  fallback, and OS secret store.
- A runtime's refusal names a credential failure by its code only:
  `missing_auth_token` is a missing token and `invalid_auth_token` a rejected
  one (specification 11 §6.9.6); its text is never read. A token travels on a
  trusted channel to a Unix socket and to a TCP endpoint on this computer
  (`localhost`, a `127.0.0.0/8` address or `[::1]`); any other TCP endpoint is
  an untrusted plain-TCP channel, and a blank, unreadable or serial endpoint
  has none.
- A credential crosses the language server's channel only where no trace logs
  it (5 November 2026). The language server never logs the messages it
  receives or sends, whatever `RUST_LOG` says (specification 43, AT-08). Its
  `initialize` answer names the credentials it receives or answers
  (`capabilities.experimental.credentials`):
  - the channel's own request fields:
    - `authToken`, a runtime's access token: run targets, HMI deployment and
      a simulator journey's target;
    - `controlAuthToken`, for Live Values;
    - `cookie`, a named HMI session's (specification 43, AT-08);
    - `runtimeToml`, a project's `runtime.toml`, whose `[runtime.control]` and
      `[runtime.mesh]` hold tokens: the HMI users;
  - the secret configuration keys of specification 11 §6.9.7 (`password`,
    `auth_token`, `token`, `credential`, `credentials`, `secret`,
    `client_secret`, `private_key`), which a protocol form or Devices &
    Connections sends by name;
  - the answer of `trust-lsp.simulatorControl` `create` (§6.8);
  - the answer of `trust-lsp.devicesTraffic` `read` (§5.15): a socket
    block's traffic, which may hold the passwords that a protocol sends
    (specification 49 §8 item 3), and which a trace would keep in VS Code's
    log files.

  A field carries a credential when it holds non-blank text. The HMI colour
  command therefore names its colour token `colourToken`.

  While the language client's trace logs each message's parameters, the
  extension refuses such a command before it sends anything. The caller gets
  `UNSUPPORTED_CONTEXT`, and the user gets a warning naming the setting, with
  Open Settings, at most once a minute. The trace logs parameters with
  `trust.languageServer.trace` at `verbose`, or with `trust-lsp.trace.server`
  at `verbose`, at `compact` or in the `json` format. A simulator launch whose
  control token is refused this way stops with that refusal instead of starting
  without a token. A language-model tool never sends or receives such a
  command, whatever the trace.
- Remote Connect verifies control authentication. Debug checks `debug_enabled`
  before opening an attach session. Managed token parsing accepts only root
  `runtime.control`, including its root dotted form; an identically named key
  below another table does not supply runtime-control authority.

### 6.5 Lifecycle execution and bounded recovery

- Managed-runtime list/status projection preserves the authoritative
  `running`, `stopped`, `starting`, and `stopping` states. A missing or unknown
  status is `Status unavailable`, never `Stopped`; the sidebar keeps Start
  visible but disabled until a successful status refresh.
- Start completes Compile successfully before launch dispatch. A failed
  Compile prevents launch. Successful simulator Start also requires the
  post-launch I/O acceptance probe; background polling failures after an
  accepted Start do not become persistent Start failures.
- Stop is idempotent when the matching session has already disappeared,
  publishes the fresh lifecycle state only after termination, and managed Stop
  disconnects the matching Live Values session.
- Start and Update requests are bounded. Timeout and failure text is
  human-facing and MUST NOT expose raw local paths, adapter JSON, or debug
  console noise. Managed logs likewise render readable event summaries rather
  than raw JSON records: each record as `[level] event key=value …` with its
  details in the order the runtime wrote them and `ts` left out, any other line
  as it is.

### 6.6 Gates

The language server decides whether Start, the Simulator's Online Change and Debug
may run (`trust-lsp.compileGate`). The extension sends the error count of every
file VS Code shows in Problems, the last Compile and the selected target's
status, and shows the answer. The controller bar (§6.1) takes the answer into
its own rules: a reason disables the Start of the Simulator and of a managed
runtime, which build the saved project, the Simulator's Online Change and every
target's Debug, and a Start held back so names its reason in the attention
line. A connected runtime's Start runs the installed program and is not held
back; its Download and Online Change build the project and name a failed
build's first error (§6.1).

- An error in a Structured Text source (`.st`, `.pou`) blocks a verb with
  `Fix N error(s) to <verb>.`. An error in a configuration file blocks it with
  `Fix <file> to <verb>.`, also beside source errors. The configuration files
  are those whose text the runtime checks, `runtime.toml`, `io.toml`,
  `simulation.toml`, `ads.toml` and `opcua_client.toml` (§12.3), and the
  project's settings file by each of its names, `trust-lsp.toml`,
  `.trust-lsp.toml` and `trustlsp.toml`, in any letter case. A file in a folder
  of the HMI is none of them, whatever its name (`hmi/pages/io.toml`,
  specification 14 §6.6.12). The reason names each configuration file in
  error once, in that order, as a sentence lists them: `Fix runtime.toml and
  io.toml to start.`, `Fix runtime.toml, io.toml and ads.toml to start.`.
  Errors in other files do not gate.
- Without errors in Problems, a failed Compile blocks the same way, by the kind
  of its error issues: an issue about a configuration file, or whose code names
  the configuration (such as `config.resource`), is a settings error of its
  file, else of `runtime.toml`, and the count is the report's error count. A
  Compile that passed, is stale after a save or has not run blocks nothing.
- (Until 14 December 2026, checklist G629, every settings error was named
  `runtime.toml`, also one in `trust-lsp.toml`, and an error in `io.toml`,
  `simulation.toml`, `ads.toml`, `opcua_client.toml`, `.trust-lsp.toml` or
  `trustlsp.toml` in Problems did not gate.)
- Only Start is gated as the primary action. The Simulator's Online Change
  is gated by Problems and the last Compile; the
  `trust-lsp.debug.reload` command by Problems alone.
- Debug is unavailable while its gate blocks it, with the gate's reason as its
  title, and while the target is unreachable or starting
  (`Debug is unavailable until the target is reachable.`).
- The Compile button shows the errors in Problems (`N error(s) — see
  Problems`) before the last Compile's.
- While the language server is not running no gate blocks; Start still
  completes Compile before it launches (§6.5).

### 6.7 Simulation speed

The `Simulation Speed…` chooser offers 1×, 2×, 5×, 10×, 20×, 50× and 100×,
with the speed of the selected target marked, and saves the choice in the project's
`simulation.toml`
(`[simulation] time_scale`, specification 46 §6.1 item 5), changing only
that line, or adding the key after the `[simulation]` header, or the table
before the first table; the file lies beside `runtime.toml` (the workspace
folder, else its `bundle` folder). The selected simulator takes the speed at
once with `config.set` only while it runs and has a control endpoint; a
managed runtime only saves it. A runtime that the window connects to takes the
speed at once while the bar's speed row offers a change: the language server
reads the target again, sends `config.set` with `simulation.time_scale` when
the target is still the one the bar was drawn for and the row still offers the
change, and saves the speed in the project's `simulation.toml` once the runtime
took it (`trust-lsp.runTargets`, `controllerSpeed`); otherwise it sends and
saves nothing and says why. The language server saves the file and names the
Simulator's request (`trust-lsp.simulationSpeed`).

### 6.8 Simulator control endpoint

A simulator that Start or a launch configuration without `controlEndpoint`
launches serves its control API on an endpoint, and with a token, that the
language server names (`trust-lsp.simulatorControl`): on Linux and macOS the
socket `trust-debug-<h>.sock` in the system temporary folder, and on Windows
the loopback endpoint `tcp://127.0.0.1:<port>`, where `<port>` is 20000 plus
the value of `<h>` modulo 20000, below the dynamic port range from 49152 that
Windows hands ports out from, or, when that port does not bind because another
workspace's simulator or another program holds it, or the language server named
it for another workspace folder in the session, the next port that binds and
is not so named, at most 64 ports on and from 39999 back to 20000; `<h>` is the first 8
hexadecimal digits of the SHA-256 of the workspace folder's path. On every platform the token is a new
one of 32 bytes from the operating system's secure random source as unpadded
base64url (specification 11 §6.8.0a). The simulator's control server requires
a token on a TCP endpoint, so a launch configuration that names a TCP
`controlEndpoint` without `controlAuthToken`, and a launch that names no
endpoint where the debug adapter's default is a TCP port, gets a new token from
the debug adapter, which the adapter uses for its own requests. The extension
asks once per workspace folder in a VS Code session, so the launch and Devices
& Connections (§5.1) use the same endpoint and token. A launch configuration's
own `controlEndpoint` is used as it is, and the debug adapter connects to the
simulator it launched at the endpoint that the simulator's control server
bound. Before Start launches on a TCP endpoint,
the language server tries to connect to it for at most 300 ms; when a program
accepts the connection, Start is refused with `The runtime port is already in
use.`

When a debug session attaches to a runtime, the extension names the session,
its workspace folder and the endpoint it attached to to the language server
(`trust-lsp.attachedRuntime` `{ session, folder, endpoint }`), and names the
session with `endpoint: null` when it ends, so that inline values show the
attached runtime's values while the session lasts (specification 14 §7.1.2);
two sessions of one folder keep their own records, and the later serves the
folder's documents.
It names no token: the language server finds the token of the folder's own
runtime itself. A Debug attach session starts in the workspace folder of
the runtime's project, which is the folder it names: the folder whose settings
named the endpoint and token, the project folder of a managed runtime that
Start started, or the folder whose settings Devices & Connections reads; that
folder is the session's working folder and runtime root. The runtime-source
options that an attach configuration carries win over the folder's settings.

### 6.9 Run targets and runtime requests

The language server decides what the sidebar, the status bar, Live Values and
the runtime lifecycle show of a runtime; the extension shows its answers.

- Every control request of the extension to a runtime goes through
  `trust-lsp.runtimeRequest`: it reads the endpoint, connects, sends the
  request and decodes the answer as a result, a refusal with its code and the
  result a refusal carries, or a failed transport. A probe connects and sends
  nothing.
- `trust-lsp.runTargets` answers the configured target's status and
  credential channel (`target`); the target list, the selected target with its
  status and its one action, whether the compile gate can block that action
  (an enabled Start, §6.6), the endpoint that selecting a target points the
  runtime settings at, and the runtime the status bar names connected
  (`selection`); the Live Values status with the row operations of §4.1 and
  whether a Force must be armed (`liveValues`); the I/O state of the runtime
  that the window is connected to, and Write, Force and Release on it, without
  a debug session (`liveIo`, `liveIoAct`, §4.1); the running values of the
  visible part of a source while its PLC runs (`runningValues`,
  specification 14 §7.1.3); the simulator's speed and its
  words (`speed`); the Connect check of §5.1 (`connect`); the kind of a
  failure from its text, or of a simulator Start whose session ended
  (`failure`, §5.10); what Live Values says when it has no session to read
  (`unavailable`, §4.4); the run target that the HMI Builder's
  Live mode and Deploy talk to (`hmiTarget`, specification 39 §11 item 6); and
  the managed runtimes with their states, the outcome of a managed Start or Stop
  and the managed logs (`managed`, `managedOutcome`, `managedLogs`); and the
  controller bar of the selected target (`controller`), the window's connection
  (`controllerConnect`, `controllerAccept`, `controllerDisconnect`) and the bar's control requests,
  each sent once after the target is read again (`controllerAct`), and its
  Download and Online Change (`controllerDeploy`, §6.1).
- The status bar shows the selected target as the sidebar names it, then the
  state of its controller bar (§6.1) in lower case, with an icon for the bar's
  tone: for example `truST: Line 3 not connected` or `truST: Line 3 running ·
  debugging`. A running Simulator shows its speed and whether it runs or is
  paused instead (specification 35, B9.2). A runtime that answers without a
  connection, such as one started outside the extension or the project's own
  runtime right after it is selected, is `not connected` until Connect, from
  the bar or from any other surface, connects it (§6.1). The language server
  names the runtime the extension is connected to (`selection`'s entry of that
  runtime): the project's own runtime by its own name (§5.1); else the name the
  extension gave the runtime, which is the debug session's target name or, for
  a runtime that answered Connect but keeps debugging disabled, the name
  Connect was given; else `runtime` for a local control socket, else the
  endpoint without its scheme. The side panel's list, the status bar and HMI
  Live name it the same way (specification 39 §11 item 6). Live Values' header names the runtime it shows the same way
  (`liveValues`' `targetLabel`, §4.3): online with or connected to the
  project's own runtime, by its own name (§5.1), whichever action connected it (the side
  panel's Connect, Live Values' Start or the canvas's) and whatever name that
  action gave the debug session; online with or connected to another runtime,
  with or without a debug session, by the name saved for its endpoint, else the
  name Devices & Connections gives it (§5.1), as the Target list names it; else
  the debug session's target name. The Simulator keeps its own name.

### 6.10 The Rust crate's build diagnostics

The Simulator's build of a project with Rust POUs, at a launch and at Update
running simulation, puts the compiler's errors and warnings of the project's
crate in Problems, each at its place, with the source `truST (rustc)`
(specification 48 RU-44). After each such build, whether it succeeds or fails,
the debug adapter sends the custom event `trustBuildDiagnostics`: its `source`,
and its `diagnostics`, each with its file's absolute `path`, its `severity`
(`error` or `warning`), the compiler's `code` (`null` without one), its
`message`, and `line`, `column`, `end_line` and `end_column`, 1-based, a column
in UTF-16 code units and the end after the last character (specification 11
§6.8.1c). The extension shows them as they are, in place of the last build's: a
build without diagnostics clears them, and they stay after the session ends until
the next build. They lie in `.rs` files, so they do not gate (§6.6).

## 7. Libraries

- Libraries is reachable from the project sidebar and `Open Libraries`.
- It loads and packages the shared truST theme, uses shared buttons, and MUST
  NOT establish a private token layer.
- OSCAT and PLCopen Motion are curated. Catalog installation remains hidden
  until its backend exists. Empty copy is
  `No libraries added. Add OSCAT, PLCopen Motion, or your own.`
- Failed add remains an alert with `Fix and retry`; success clears stale error.
- Installed/update state comes from the project's vendored copy, preferring its
  package version over stale project information.
- Counts use correct singular/plural grammar.
- The symbol browser supports complete-collection search and pagination,
  declaration detail, copy, and insertion into a visible Structured Text
  `VAR` block.
- Read-only files use `View source`; updates name the target version.
- The panel's entries (status, version, update offer, symbols with their
  declaring line and insertion snippet) and every edit it makes (vendoring
  OSCAT or PLCopen Motion into `libraries/<folder>`, a local library's
  `[package] version = "0.1.0"` manifest template only after the user agrees,
  the Git pin's selector, the dependency entry) are answered by the language
  server's `trust-lsp.projectLibraries`; Plant is added by the HMI Builder's
  bundled-library install, whose packages, nested dependencies, files and
  manifest entry the language server's `trust-lsp.hmiLibraries` answers. `View source` opens the library's first `.st` or
  `.pou` file in path order and appears only when one exists.

## 8. Shared HMI and visual-editor contract

### 8.1 Shared theme and runtime placement

- SFC, Statechart, Ladder, and Blockly use the truST sidebar for lifecycle and
  Live Values for values. They MUST NOT embed runtime, I/O, runtime-settings,
  or compile-diagnostics panels.
- They retain the shared Structured Text generation, launch, attach, and debug
  command route from `17-visual-editors-runtime-unification.md` sections 1-4.
- Devices & Connections, Control Studio, and all four visual editors consume
  `src/webview/theme.css`; React/inline styles consume shared
  `src/webview/theme.ts` roles. Parallel private theme layers are forbidden.
- Shared protocol roles are `protocolBlue`, `protocolOrange`,
  `protocolGreen`, `protocolCyan`, `protocolRed`, `protocolPurple`, and
  `protocolMuted`. Shared topology roles are `roleHostBg`,
  `roleHostBorder`, `roleRuntimeBg`, `roleRuntimeBorder`, `roleEndpointBg`,
  `roleExternalBg`, and `roleExternalBorder`. The CSS layer MUST expose the
  corresponding `--trust-protocol-*` and `--trust-role-*` tokens.
- Filled primary actions use VS Code button background, hover, and foreground
  roles, never focus/accent as the fill.
- Shared theme defines dark-high-contrast, light-high-contrast, and
  forced-colors behavior for surfaces, inputs, borders, identity, primary
  actions, and focus outlines.
- Default minimap/statistics overlays MUST NOT obscure the program.

### 8.2 HMI

The HMI Builder editor and its pages are specified in
`docs/specs/39-hmi-builder.md`.

### 8.3 Common authoring shell

- All four editors share product header, workspace, canvas, inspector, section,
  button, and input treatment. Inspectors name their actual surface.
- Right-pane order is `Tools`, `Edit`, `View`, with one Fit View placement.
- Preview ST does not write; Generate ST writes or offers to save the companion.
- Invalid SFC, Statechart, and Blockly models offer `Open as text` in VS Code's
  default text editor for the same file.
- Ladder contacts/coils resolve mapped variables and show symbol and address
  separately. Edit strokes are neutral; live power flow owns live wire color.
- The EtherCAT ladder fixture maps `%MX1.0` to the symbol `Step0Active`.
- Dashed treatment denotes missing live topology proof. Devices & Connections
  follows section 5.7; an established degraded or error link remains solid and
  communicates health through semantic status treatment.
- Blockly derives workspace, toolbox, flyout, block, and category presentation
  from shared theme and counts all live workspace blocks.

### 8.4 SFC, Statechart, and visual hygiene

- SFC Add Step, Split, and Join place nodes relative to the graph and reframe
  after mutation commits.
- SFC transitions use an IEC-style perpendicular bar and offset condition
  label. Backward/skip routes use side handles; initial steps are distinct.
- Statechart import, Add State, and Auto Layout reframe after mutation.
  Spacing and side routes leave room for labels.
- Product/semantic colors outside theme modules use shared CSS/React roles;
  private hex/RGB colors are forbidden.
- Network, SFC, and Statechart grids use the shared grid-line role.
- Blockly toolbox labels use normal foreground. Generated-code actions use
  shared buttons and no emoji; layout CSS does not override button chrome.
- Parse failures use user-facing `Could not open…` recovery, not
  `Editor Error`.

## 9. Tooling and example truth

- Extension-test and development binary resolution MUST honor
  `CARGO_TARGET_DIR` before the repository `target` directory. This is a
  developer-workflow contract, not a visual claim.
- OPC UA and ADS server examples expose scan-driven globals: `TankLevel`
  increments by `1.0` during continued ST execution. OPC UA derives
  `PumpRunning` from `TankLevel > 50.0`; ADS derives it from
  `TankLevel > 40.0`.
- When optional local runners are present, they MUST prove a before/after
  change to `TankLevel`, not merely read its static initializer. Their absence
  is not evidence that a runner executed.

## 10. Proof limits and remaining authority gaps

- Source-contract tests do not prove rendered visibility, focus order,
  keyboard accessibility, responsive behavior, or contrast ratios.
- Workflow-copy assertions do not prove produced VSIX contents.
- Selection among multiple configured ADS or OPC UA client connections remains
  unspecified; this batch requires only one configured connection to browse.
- Positive focus/invocation of shared Run and Live Values from every visual
  editor requires a rendered journey; removal of duplicate panes is not that
  proof.

## 11. Existing authoring workflow contracts

### 11.1 Native Testing and snippets

- Native Testing MUST discover the test declarations of specification 22
  ("Test POU discovery": `TEST_PROGRAM`, `TEST_FUNCTION_BLOCK` and a `PROGRAM`
  with `{attribute 'test'}`), run all or one selected test through the registered
  test command, and project pass/fail results into the test-controller state.
- Refresh MUST remove results for declarations that disappeared and preserve
  results for declarations that remain.
- The language server finds the tests (`trust-lsp.testDiscovery`) by
  specification 22, Test POU discovery: namespace-qualified names and one-based
  declaration lines, from an open editor's text where a file is open; without
  named files, every `.st` and `.pou` file in any letter case (19 §3) below the workspace
  folders outside `node_modules`, `target` and `.git`. A test runs in the
  nearest folder at or above its file that holds `src` or `sources`, else in
  its workspace folder; a `trust-dev test` result belongs to the test with the
  same file, line, kind and name, the name in any letter case.
- The snippet contribution MUST be registered under identifier-friendly
  aliases. Its JSON MUST parse and contain the required declaration patterns.
- A snippet syntax check proves validity only after affirmative parser/LSP
  analysis completes. Observing an initially empty diagnostic collection is
  not proof of valid Structured Text.

### 11.2 OPC UA browse-to-save identity

- A browsed OPC UA leaf's raw `node_id` is its protocol identity. Display
  labels, sanitized identifiers, and tree paths MUST NOT replace or merge that
  identity.
- React/tree keys prefer raw `node_id`, then the source node ID, then the path.
  Leaves with colliding sanitized IDs or equal paths but different raw NodeIds
  remain distinct and preserve browse order.
- A leaf without a raw NodeId cannot be saved. Saved points round-trip the raw
  NodeId and the apply-ready data type; generated variable names are
  deterministic and valid identifiers.
- Write access requires both server-writable evidence and explicit user
  opt-in. Username mode carries credentials; anonymous mode does not.
- Connection assembly requires a usable endpoint and at least one usable
  point. Browse failures use one product recovery action and human-facing text,
  never raw backend status tokens.
- Saving the ticked leaves adds one connection to the project's OPC UA client
  (specification 11, communication apply mutation and security): every
  connection that the client file holds stays with its login, and a server
  that it already reads under the same name and endpoint gets the leaves that
  it does not bind yet.
- Browse follows the server's continuation points up to the configured depth and
  node limits. When a limit stops the tree, the browse result carries a warning
  naming that limit, and no truncated tree looks complete.

### 11.3 PLCopen import and export workflow

- Import and export cancellation is side-effect free. Missing input, missing
  project, missing runtime binary, malformed XML, and command failure produce
  actionable, operation-specific errors. The runtime binary is missing when
  Node cannot start it and names the failure by the code `ENOENT`; the words
  of an error never decide it, so a failure that only says `not found` is a
  failed run with its own text.
- Import into a nonempty target and export over an existing file require
  explicit confirmation before mutation.
- The export command sends the selected project, file and adapter to Rust
  with `--json --if-exists ask`. Rust checks the paths and reports either
  `confirm_overwrite` for an existing regular XML file or `exported`
  with the completed report. Only an explicit Overwrite answer authorizes
  a repeat with `--if-exists replace`. A refusal or dismissal leaves all
  files untouched. Rust creates the parent directory during publication,
  checks the paths again on a repeat and retains the Siemens adapter's
  refusal to replace an existing SCL bundle. The extension presents the
  summary and opens the returned absolute artifact paths.
- Successful import and export preserve the selected project/file identity and
  complete atomically from the extension user's perspective.
- PLCopen interchange carries Structured Text bodies. A POU with a Ladder (LD),
  FBD or SFC graphical body is skipped with its diagnostic (`PLCO215` to
  `PLCO217`); the visual editors have no PLCopen interchange of their own.

### 11.4 Visual-model transformations and generated execution

Every rule about a Ladder, Blockly, Statechart or SFC program is the language
server's (crate `trust-visual`). The editors draw the program and handle the
pointer (drag, snap, the wire being drawn); they reach every rule through
these commands and show the answers:

| Command | Answers |
|---|---|
| `trust-lsp.visualCompanion` | the Structured Text companion and runtime entry of a program |
| `trust-lsp.visualSources` | the glob of every visual program, for the save hook and Sync |
| `trust-lsp.visualValidate` | the editor's Validate: the problems of a program |
| `trust-lsp.visualParse`, `trust-lsp.visualFormat` | a file as the editor's model, and the model as file text |
| `trust-lsp.visualEdit` | an edit the editor stores in the file |
| `trust-lsp.visualNew` | the name rule and the file of a new program |
| `trust-lsp.visualImport` | the shape check and the file name of an imported copy |

- Ladder edits preserve deterministic IDs, ordering, declaration
  reconciliation, branch topology, and auto-route geometry. A new element,
  rung, branch node or wire gets the smallest free numbered id of its kind
  (`contact_1`, `rung_2`, `edge_<rung id>_3`), and a new timer, counter,
  compare or math block the smallest free instance name (`T_1`, `C_1`,
  `CMP_1`, `MATH_1`) with its operands declared as locals. Invalid shortcut or
  topology requests fail without partial mutation.
- A number typed into the Ladder properties panel (timer preset in
  milliseconds, counter preset, position X or Y) is read by the language
  server (`trust-lsp.visualEdit` `setNumber`) as JavaScript's `Number(text)`
  reads it: a decimal number with an optional sign, fraction and exponent, or
  a `0x`, `0o` or `0b` integer, with blanks around it. A timer preset is
  rounded half up and a negative one becomes 0; a counter preset is rounded
  half up; a position snaps to the 20-unit grid. Blank, non-numeric or
  non-finite text is refused with a message under the field, and nothing is
  stored. Dragging an element snaps it in the editor.
- The text and choice fields of the Ladder properties panel (an operand, a
  type, a timer's or counter's instance and connections, a block's operator)
  are stored by the language server (`setField`): a choice field takes only
  the values of specification 16 §3, and any other value is refused with a
  message under the field. A changed operand reconciles the implicit locals
  (specification 16 §5). Toggling a contact (`toggleContactType`) turns NO
  into NC and back.
- Deleting a Ladder element (`removeElement`; 1 November 2026) takes its term
  out of the rung's logic, as CODESYS and TwinCAT do: its wires go with it,
  and each node that fed it is wired to each node it fed unless another path
  still joins the two. A series element closes the gap (`A AND X` without `X`
  is `A`), and an element that was a parallel leg on its own leaves the other
  legs (`A OR X` without `X` is `A`). Its implicit locals that no element
  names any more are removed. Clear wiring (`clearWiring`) removes every wire
  of the rung, which then runs as one series chain from left to right.
- Blockly lowering preserves connected statement order, control-input slots,
  variable identity, and deterministic inference for supported untyped numeric
  variables.
- SFC topology validation accepts a well-formed parallel split/join and rejects
  missing continuations or fewer than two branches.
- The SFC companion executes the chart by IEC 61131-3 §6.7 as
  `sfc-profile.md` ("Execution of a visual SFC") states it: a parallel split
  enters all its branches together and a join leaves them together when every
  branch's last step is active and its conditions hold; transitions clear
  together, in priority order; actions run with final scan under the
  qualifiers N, R, S, L, D, P, SD, DS, SL, P1 and P0 of Table 59, with their
  durations; each step is read as `<step>.X` and `<step>.T` (Table 54). A
  transition's Priority field in the SFC editor's properties sets its
  `priority` (a whole number from 0, the lowest first; empty for none), which
  Validate checks.
- Ladder, Blockly, Statechart, and SFC execution authority is the generated
  Structured Text companion `<base>.st` and runtime entry
  `<base>.visual.runtime.st` (`17-visual-editors-runtime-unification.md` §3).
  Companion generation preserves declared symbols, addressed globals,
  topology, and event/action inputs. Saving a program, Sync Structured Text,
  and an editor's Generate write the same two files; no other Structured Text
  file is written for a visual program.
- A direct address that a program names becomes one global
  `ld_io_<address>` that the runtime entry declares `AT` the address, typed by
  the address size (`03-variables.md` §5: `X` `BOOL`, `B` `BYTE`, `W` `WORD`,
  `D` `DWORD`, `L` `LWORD`); a declared variable keeps its declared type at its
  address. An address written in a comment, a pragma or a string literal of
  the companion, such as a Blockly comment block's text, is only text: it is
  neither declared nor rewritten. A text written like an address that the
  runtime's address parser refuses (such as `%IX0.9`) makes a Ladder program
  untranslatable.
- A Ladder operand or a Statechart action target written like an address that
  the runtime refuses makes the program untranslatable; an output is never
  skipped silently.
- Text the companion writes is Structured Text: strings use the escapes `$'`
  and `$$` (`01-lexical-elements.md` §9), and a name or message inside a
  generated comment cannot end the comment or, in a `//` comment, the line.
- A Blockly chain that leads back to itself is reported as a warning and left
  out of the companion.
- Statechart Validate refuses a chart its companion cannot be made of: no `id`,
  no state, or an action mapping in use without an action type. The editor's
  action-mapping panel shows the actions that states and transitions name
  without a mapping, and the mappings nothing names, as the language server
  answers them.
- The Statechart auto-transition timer and an action-mapping value are read
  by the language server from the text typed (`trust-lsp.visualEdit`
  `afterDelay`, `mappingValue`). A blank timer removes the delay; otherwise
  the timer is a number of milliseconds from 0 (read as `Number(text)`, its
  fraction dropped), and other text is refused with a message while the
  transition keeps its delay. A mapping value of exactly `true` or `false` is
  a Boolean, text that reads as a finite number is that number, and any other
  text, blank text included, is kept as text.
- A webview asks its host for every dialog, since VS Code's webview sandbox
  ignores `alert`, `confirm` and `prompt`. The Statechart's Add action mapping
  asks for the name in VS Code's input box; the language server refuses a
  blank name or one that a mapping already has, and gives the new action a
  mapping that writes `TRUE` to `%QX0.0` (`trust-lsp.visualEdit`
  `addMapping`). Deleting a mapping asks in a modal VS Code warning. Ladder's
  Find and replace asks for the symbol or address and its replacement in VS
  Code's input boxes, Escape on either asking nothing more, and says how many
  it replaced.
- SFC Validate checks the chart on the canvas and refuses a chart its
  companion cannot be made of (`sfc-profile.md`, "What Validate refuses");
  saving, Preview ST and Generate ST show those findings instead of a
  companion. Preview ST shows the companion without writing a file; Generate
  ST writes the companion and runtime entry. An action's duration is typed as
  a `TIME` literal and checked by the language server.
  A file whose steps or transitions are not lists, or a parallel split or join
  without `branchIds`, opens with the reason instead of failing.
- Saving a Statechart keeps the chart's `id`; saving an SFC keeps its `name`
  and metadata (`author`, `description`, `created`, `version`) and sets
  `metadata.modified` to the time of the save.
- A Statechart file names each state once and starts in one state. A new
  state (`trust-lsp.visualEdit` `addState`; 2 November 2026) gets the smallest
  free name `State<n>` and the id `state_<name>`; adding an initial state
  while one exists is refused with the reason. Saving a chart in which two
  states share a name, or more than one state is initial, is refused with the
  reason and writes nothing, since the file would keep only one of the two
  states or one start.
- Deleting SFC nodes and transitions (`deleteSelection`) deletes the selected
  ones and every transition into or out of a deleted node, as the language
  server answers them.
- The runtime entry runs the companion in one task with
  `INTERVAL := T#20ms` and `PRIORITY := 1`.
- Ladder division is Structured Text division: a zero divisor faults as it
  does in Structured Text (`16-ladder-profile-trust.md` §4).
- The editors have no execution engine, runtime controls, runtime settings or
  I/O pane of their own (`17-visual-editors-runtime-unification.md` §5): a
  visual program runs through its runtime entry, and its values show in Live
  Values.
- A new program's name is trimmed and may end with the suffix of its kind,
  which is cut; what remains must be one or more letters, digits, hyphens or
  underscores. The new file is the template of its kind with that name.
- An import accepts a JSON file of the shape of its kind: a Ladder program has
  a `networks` array, a Blockly workspace a `blocks.blocks` array, a Statechart
  `id` and `states`, an SFC `name`, `steps` and `transitions`. The copy keeps
  the file name and gets the suffix of its kind when the name lacks it, so it
  opens in its editor and gets its companion.
- An imported Ladder, Statechart or SFC file that already lies inside the
  workspace folder opens where it is; a file outside it, and every Blockly
  workspace, is copied. A file lies inside the folder when the folder's names
  begin its path, name by name, so `/ws-other/a.sfc.json` is not inside `/ws`.
  On Windows and macOS, whose file systems ignore case, the names match in any
  case, as VS Code compares paths there.
- Creating a Ladder, Blockly, Statechart, or SFC program opens the new file in
  its visual editor, in the active editor group and with focus. With
  `trust.visual.openStructuredTextCompanionOnCreate` on, the generated
  Structured Text companion is written and opens beside it without taking
  focus; with it off, no companion opens, and the companion is written only
  when `trust.visual.generateStructuredTextCompanions` is on.
- While `trust.visual.openVisualEditorsAutomatically` is on, a `.ladder.json`,
  `.statechart.json`, `.sfc.json`, or `.blockly.json` file opened as text also
  opens in its visual editor. A file already shown in its visual editor in the
  current window session stays in the text editor, so `Open as text`
  (section 8.3) keeps working.

#### 11.4.1 Execution engines and runtime panes removed

The TypeScript Ladder, Blockly, Statechart and SFC executors, their runtime
clients, the embedded runtime and I/O panel, its controller and bridge, and
the PLCopen Ladder interchange that only tests reached were removed on
26 October 2026 with the tests that locked them. No editor-specific component
defines visual execution: the generated Structured Text is the only execution
path, and its rules are tested in `trust-visual`.

### 11.5 HMI authoring

HMI authoring workflows are specified in `docs/specs/39-hmi-builder.md`.

### 11.6 Libraries, project creation, persistence, and focused recovery

- Library dependency edits preserve unrelated manifest structure. Path and Git
  dependencies parse deterministically; a Git dependency has exactly one
  reviewed pin selector; update and removal mutate only the selected entry.
- Library code actions are offered only for known OSCAT or PLCopen Motion
  symbols when the corresponding dependency is absent.
- The panel reads `[dependencies]` by the language server's own rules,
  including `[dependencies.<name>]` tables. An updated entry keeps its place
  and the comment above it, a new entry ends `[dependencies]`, and a removed
  entry takes the comment directly above it. A Git pin of 7 to 40 hexadecimal
  digits is `rev`, an optional `v` followed by `<digits>.<digit>` is `tag`,
  anything else is `branch`. Library code actions come from the language
  server: a QuickFix `Add <library> to this project` that runs
  `trust-lsp.libraries.add`.
- Create Project is cancellation-safe at every prompt, requires confirmation
  before using a nonempty target, produces parseable/buildable ST and TOML, and
  resolves single-root and multi-root workspace targets deterministically.
- Created control-lesson projects MUST persist their lesson identity and exact
  project location. The language server keeps that record of copies, a file in
  the extension's global storage, replaced whole, which reads back in every
  window of the profile as §3.2 requires of the landing intent; VS Code's
  `globalState` does not, and a value written there just before the window
  reloads to open the copy can be lost. Windows of the profile that record
  copies at the same time take turns, so that each copy is kept. Lesson ids
  that an earlier version kept in `globalState` still count as opened, and the
  copies it recorded there are still offered and count as the record's copies
  do. The record is additive, so two copies of one lesson remain independently
  reopenable and creating a project MUST NOT imply that its lesson is complete.
  Continue may select only a retained location whose project still exists. A
  deleted or moved location remains a visible project record with explicit
  recovery guidance; it MUST NOT be silently replaced by another copy or by a
  newly created project. A retained-copy action asks the language server for
  the lesson's copies again and uses a QuickPick of their exact saved
  locations; a missing location offers Locate moved folder or Cancel. Without
  the language server's answer it says why and offers nothing.
  The generic Open existing folder picker remains separate from Create another
  copy.
- Visual right-pane width persistence uses stable per-editor keys, clamps
  configured bounds, prefers VS Code webview state, falls back to local
  storage, and falls back again to the default for invalid values. It governs
  authoring panes only.
- Compile reports actionable missing-runtime and report-version mismatch
  recovery. Runtime source options preserve explicit include globs and apply
  documented defaults only when they are absent.
- The simulator compiles the files its runtime source options choose: the
  include globs below the project folder (`**/*.{st,ST,pou,POU}` by default),
  less the exclude globs and the files whose first 20 lines hold an ignore
  pragma (`@trustlsp:runtime-ignore` by default), plus the entry, which is
  always taken, and the sources of the project's local package dependencies.
  One implementation (`trust_runtime::runtime_sources`) serves the debug
  adapter and the language server. This selection is not the build's:
  `trust-runtime build` and `check` take every source below `src/`, while the
  simulator keeps marked test sources out (specification 38 §3).
- Before a debug session starts, every `PROGRAM … : <type>` entry of its
  CONFIGURATION names a PROGRAM that those sources declare, by its
  namespace-qualified name or, for a type without a namespace, by its own
  name; test programs (`TEST_PROGRAM`, or a `PROGRAM` with `{attribute 'test'}`,
  specification 22) and configuration instances declare no PROGRAM type. Otherwise the session does not start, and the message names
  the unknown types (`trust-lsp.runEntry`). An open editor's text counts
  instead of its file.
- A debug session starts from a CONFIGURATION file: a Structured Text file
  below the workspace folders, outside `node_modules`, `target` and `.git`,
  whose syntax declares a `CONFIGURATION` (the word in a comment does not
  count). With several, Start lets the user pick; an automatic start takes the
  one it started from last, else the only one in the workspace folder of the
  active Structured Text file, else the first by path, and notes its choice in
  the debug output (`trust-lsp.runEntry`).
- Without one, Start writes a default CONFIGURATION that runs one PROGRAM in
  task `MainTask` every resource cycle. Its `RESOURCE` and task interval are
  the `[resource]` name and `cycle_interval_ms` of the project's
  `runtime.toml`, which a build requires the program to match (specification
  11 §6.8.1d), else `Res` and 10 ms, the simulator's cycle without one
  (specification 13). Its PROGRAM is one that the active file declares, else
  one that the simulator's sources declare: Start lets the user pick among
  several, and an automatic start takes the active file's first, else the
  first by name. The file goes to the workspace folder of that PROGRAM's file,
  else the only folder, else the folder the user picks (an automatic start:
  the active file's folder, else the first). It is `configuration.st`, else
  the first free name of `configuration_2.st` to `configuration_100.st`; an
  existing file is never overwritten.
- Live Values MAY retry a bounded transient-busy mutation. The retry does not
  authorize immediate success before a newer runtime state confirms the
  mutation.

## 12. Project configuration files

A truST project keeps its settings in TOML files: `runtime.toml`, `io.toml`,
`trust-lsp.toml`, `simulation.toml`, `ads.toml`, `opcua_client.toml` and
`trust.toml`, and a fleet root lists its runtimes in `fleet.toml` (§5.1);
`docs/public/reference/config/` describes them. A file of the HMI with one of
these names, such as the page `hmi/pages/io.toml`, is none of them
(specification 14 §6.6.12, specification 39 §15.1). The extension
makes them easy to read and to edit. (10 December 2026, checklist G587; the
owner, after opening an example's `runtime.toml`: "how can a user know their
options? how can they know what the different settings do and what they are
for?", and "i want at least: hoover to work on all settings and the headings;
comments in all examples and tuturials; different colors in the toml files so
that its easier to read them".)

### 12.1 Colours

- VS Code has no support of its own for TOML, so the extension contributes the
  language `toml` (`TOML`) for every file whose name ends in `.toml`: its line
  comment is `#`, its brackets are `[]` and `{}`, and it closes a bracket and a
  quote as they are typed, a quote not inside a string or a comment.
- A TextMate grammar (`source.toml`) colours the parts of TOML 1.1, the version
  that the runtime reads, each by the colour that the active theme gives its
  scope:
  - a table's heading `[a.b]`: the heading as `markup.heading.table.toml`,
    which the themes set in bold, its name as `entity.name.type.table.toml` and
    its brackets as `punctuation.definition.table.begin.toml` and
    `punctuation.definition.table.end.toml`; an array of tables' heading
    `[[a.b]]` the same with `array-table` in place of `table`; a `.` in a dotted
    name or key as `punctuation.separator.dot.toml`;
  - a key, bare, quoted or dotted, in a table or an inline table:
    `support.type.property-name.toml`, as a key of a JSON file, and the `=`
    after it as `keyword.operator.assignment.toml`;
  - a string: `string.quoted.double.basic.toml`,
    `string.quoted.single.literal.toml`,
    `string.quoted.triple.basic.block.toml` or
    `string.quoted.triple.literal.block.toml`, with its quotes as
    `punctuation.definition.string.begin.toml` and
    `punctuation.definition.string.end.toml`. In a basic string, an escape that
    TOML 1.1 knows (`\b`, `\t`, `\n`, `\f`, `\r`, `\e`, `\"`, `\\`, `\xHH`,
    `\uHHHH` and `\UHHHHHHHH`) is `constant.character.escape.toml`, a
    multi-line basic string's line-ending `\` is
    `constant.character.escape.line-ending.toml`, and any other escape is
    `invalid.illegal.escape.toml`;
  - an integer, with `_` between its digits:
    `constant.numeric.integer.decimal.toml`,
    `constant.numeric.integer.hex.toml`,
    `constant.numeric.integer.octal.toml` or
    `constant.numeric.integer.binary.toml`; a float, with a fraction or an
    exponent, and `inf` and `nan`: `constant.numeric.float.toml`;
  - an offset or local date-time, a local date and a local time:
    `constant.numeric.datetime.toml`;
  - `true` and `false`: `constant.language.boolean.toml`;
  - an array's brackets and commas: `punctuation.definition.array.begin.toml`,
    `punctuation.definition.array.end.toml` and
    `punctuation.separator.array.toml`; an inline table's the same with
    `inline-table` in place of `array`;
  - a comment: `comment.line.number-sign.toml`, its `#` as
    `punctuation.definition.comment.toml`.
- Only an entry's value is coloured as a value. A line that is no heading,
  entry or comment, such as a `[` just typed at the start of a line, leaves the
  colours of the lines below it as they were.
- In VS Code's default themes, Dark 2026, Light 2026 and High Contrast, and in
  Dark Modern, Light Modern, Dark+ and Light+, a heading's name, a key, a
  string, a number, a Boolean and a comment have six different colours. The
  other built-in themes colour by their own design, as they colour a JSON file:
  High Contrast Light, for one, gives a string and a Boolean one colour.
- The colours decide nothing about a file's content: what a setting means and
  whether it is right come from the language server.

### 12.2 Hover

- Hovering a heading or a setting in `runtime.toml`, `io.toml`,
  `simulation.toml`, `ads.toml`, `opcua_client.toml`, `fleet.toml`,
  `trust.toml` or the project's settings file, `trust-lsp.toml` (also named
  `.trust-lsp.toml` or `trustlsp.toml`), shows what it is, in this order
  (owner, 11 December 2026, checklist G630):
  1. On the first line, its full name, the kind of value that it takes and
     whether the file must give it: `` **`runtime.web.auth`** · text · optional ``.
     A heading, `[runtime.mesh]` or `[[resource.tasks]]`, is a section or a
     list of sections, and a setting is a key that is bare, quoted or dotted, in
     a table or an inline table. The kinds are text, whole number, number,
     `true` or `false`, section, a list of one of these, and a table of names
     and texts or of names and sections, whose names the user chooses, such as
     the mesh's `subscribe` or `trust.toml`'s `[services]`. A setting that
     takes more than one kind names each: `simulation.toml`'s `seed` is a whole
     number or text.
  2. What the section is for or what the setting does, without the sentence
     that says what leaving it out means.
  3. **Values**, for a setting of fixed choices: one line for each value, in
     the order of the setting's list, written as the file writes it, `"token"`
     in quotes and `500000` bare, with what it means and the other spellings that
     the file accepts for it. A table of names whose values are of fixed
     choices, such as `trust-lsp.toml`'s `[diagnostics.severity_overrides]`,
     lists them as **Values of each entry**, and a name in it, such as `W003`,
     is described by them.
  4. **Settings**, for a heading: one line for each setting of the section, in
     the order of their names, with its kind, `required` where the section must
     give it, its values or else the first sentence of its description, and its
     default. A list of sections and a table of names of sections list
     **Settings of each entry**, and the heading of an entry that the user
     names, `[tasks.Fast]` or `[services.recipe]`, lists its own settings.
  5. **Default:** what leaving it out means, on a line of its own.
  6. A link to the file's page of the configuration reference.
  - Hovering one part of a dotted name describes the name up to that part: in
    `[runtime.mesh]`, `runtime` describes `[runtime]`.
  - A setting in an entry of a list of sections, a `[[resource.tasks]]` table
    or an array of inline tables, is named below the list with `[]`, as the
    runtime's own messages name it: `resource.tasks[].name`.
  - Whether the file must give a setting, or have a section, holds where the
    file has the section around it: the file need not have
    `[runtime.openot.persistence.sqlite]`, but where it has it, it must give
    `path`.
  - A key that the file accepts under a second name has a hover of its own,
    which names the other key: `driver` for the `name` of an entry of
    `io.toml`'s `[[io.drivers]]`.
  - In `io.toml`, a setting inside a driver's `params` is the driver's own, and
    the driver describes it. The driver is the one that the setting's entry of
    `[io] drivers` names, by `name` or `driver`, or in the single-driver form
    the `[io]` table's `driver`, by any name of the driver (`modbus_tcp` names
    `modbus-tcp`). The setting is named below `params`, as the hover names
    `params`: `io.drivers[].params.unit_id`, `io.params.input_points[].scale`.
    Where no driver is named, or the driver describes no settings, a key inside
    `params` has no hover. The `modbus-tcp`, `mqtt`, `gpio`, `ethercat`,
    `analog`, `pwm`, `counter` and `can` drivers describe their settings, also
    those of a table inside `params`, such as `mqtt`'s `sparkplug`, and those
    of a list's entries, such as an `ethercat` module's `model` or a `can`
    receive's `id`; `simulated` and `loopback` take none.
  - In `simulation.toml`, a plant's settings have a hover, also its
    parameters, each naming the models that take it, its actuator's, its
    uncertainties' and its validity range's, and a plant event's.
  - In `ads.toml`, a connection's settings, its points' and an array
    dimension's have a hover, named below their lists:
    `connections[].points[].dimensions[].upper`.
  - In `opcua_client.toml`, a connection's settings and its points' have a
    hover, named below their lists: `connections[].points[].node_id`.
  - In `fleet.toml`, a runtime's settings have a hover, named below their
    list: `runtime[].control_endpoint`.
  - In `trust.toml`, the settings of a service, a task, a program instance and
    a global have a hover, named below the name that the user gives:
    `services.recipe.heartbeat`; so do a measurement's in `[timing.measured]`,
    below its POU's and its target's names. A binding's key, a variable's path,
    is a name that the user chooses.
  - In `trust-lsp.toml`, a package's settings in `[dependencies]` have a
    hover, named below the name that the user gives the package:
    `dependencies.MyLib.path`. So do a library's settings and those of its
    dependencies, named below their lists, `libraries[].dependencies[].name`,
    a target's, `[package]`, which a package's own settings file gives, and the
    runtime's own keys, `[build] debug` and `embed_source` and `[signing] key`.
- A value, a comment, a key that the file does not accept, and a name that the
  user chooses whose value is neither a section nor a value of fixed choices,
  such as a binding's variable or a peer's path in the mesh's `subscribe`, have
  no hover.
- The hover reads the file as it is typed: an unfinished line elsewhere in the
  file does not stop it, and a heading below an array or inline table that is
  not closed yet still heads the settings under it.
- truST adds nothing else to the file, beyond the errors of §12.3 and the
  links and warnings of `trust-lsp.toml` (specification 14 §6.6.12): another
  extension's formatting, completion or outline of TOML files works as it does
  without truST.
- The descriptions are those of the program that reads the file, the runtime,
  or for `trust-lsp.toml` the language server and, for the keys that the
  runtime reads when it builds and runs the project, the runtime too: a
  setting that both read shows what each does with it, the language server's
  description first. Each description is kept beside the field that its
  program reads the setting into, and a test fails for a setting without one,
  so every setting that a program describes has a hover (specification 14
  §6.6.12).
- The values of a setting of fixed choices, with what each means, are kept by
  the program that reads the file, beside the check that it makes of the
  setting's value, and a test ties each list to its check: the check takes each
  listed value and each of its other spellings, also in capitals where the
  description says that the case does not matter, and refuses a value of none
  of them. `runtime.execution_backend`, which is kept only so that older files
  still load, and `bundle.version`, whose description names the one value that
  it takes, list no values; nor does a setting whose values follow a pattern,
  such as an `ads.toml` point's `type`, or that takes values of more than one
  kind, such as `seed`.

### 12.3 Errors while typing

- While `runtime.toml`, `io.toml`, `simulation.toml`, `ads.toml` or
  `opcua_client.toml` is open, VS Code shows what the runtime refuses in it, in
  the runtime's own words, as an error in the file and in Problems, and updates
  it as the file is typed (owner, 10 December 2026, checklist G587 D;
  `simulation.toml` since checklist G669, 13 December 2026). The check is the
  one that Compile makes of the file's text (`trust-runtime check`,
  specification 11 §6.8.1c), so the error goes when the file passes it; for
  `simulation.toml` it is the simulation's own reading of the file when the
  runtime starts. A check that needs more than the file's
  text, such as whether the program declares the `[resource]` that the file
  names, comes with Compile and Start; the names of the program's variables
  that the file holds are underlined as §12.6 says.
- The runtime reports the first thing that it refuses, so one error shows at a
  time; once it is fixed, the next one, if there is one, shows.
- The error marks the place that the refusal names:
  - where the text is not TOML, such as a text without its closing `"`: the
    place where TOML's reading stops;
  - a key that the file does not take, such as a misspelt one: the key;
  - a value of the wrong kind, `cycle_interval_ms = "ten"`: the value;
  - a setting that a section must give and leaves out: the section's heading;
  - a value that the runtime refuses: the setting that its message names, as
    the hover names it. `resource.cycle_interval_ms must be >= 1` marks
    `cycle_interval_ms` in `[resource]`; `io.drivers[1].name must not be
    empty` marks the `name` of the second driver, as the runtime counts from
    0; `connections 'line-b' ams_port must be >= 1` marks the `ams_port` of
    the connection `line-b`. Where the file leaves the setting out, as for
    `runtime.tls.cert_path required when TLS is enabled`, the error marks the
    nearest section around it that the file has, `[runtime.tls]`. Where
    several entries of a list have the setting, such as two
    `[[resource.tasks]]`, it marks the one in the entry that holds a text that
    the message quotes; where the message quotes none, it marks the nearest
    section around them that the file has once;
  - a message that names no setting of the file but quotes a text that one key
    of the file holds: that key;
  - a message that quotes a text that one list of the file holds: that text,
    such as a plant's command source `"Main.Levels[1]"` in `simulation.toml`,
    which the simulation refuses as neither an address nor a program variable;
  - else the file's first line.
- The error's code is that of Compile's issue for the file: `config.runtime`,
  `config.io`, `config.simulation`, `config.ads` or `config.opcua_client`. The error goes when the
  file closes; Compile's own issues stay until the next Compile, as they do
  for the sources.

### 12.4 Completion

- In the files that §12.2 names, VS Code's suggestions offer what the place in
  the file takes, from the descriptions that the hover shows (owner, 10
  December 2026, checklist G587 E). They open as the file is typed, and with
  Ctrl+Space. A suggestion of a heading or a key shows the kind of value that
  it takes and whether the file must give it, as the hover's first line does,
  and beside it the hover itself.
- **A heading.** On a line that begins with `[`: the file's sections by their
  full names, `[runtime.web]`, and each list of sections with its double
  brackets, `[[resource.tasks]]`, in the order of their names, each followed by
  the sections below it. A section that the file has already is left out,
  except one that belongs to an entry of a list, such as `[plants.parameters]`
  of a `[[plants]]` entry, which each entry may have. Choosing one writes the
  heading in place of the brackets on the line and what they hold.
- **A key.** Where a key begins or is being typed, on a line of a section or in
  an inline table, `{ … }`: the keys that the section takes and does not give
  yet, in the order of their names, as the hover's **Settings** lists them. In
  a `[runtime.mesh]` that gives `enabled = true`, they are `auth_token`,
  `connect`, `listen`, `plugin_versions`, `publish`, `role`, `subscribe`, `tls`
  and `zenohd_version`.
  - Choosing a setting writes `name = `. Where the setting offers values
    (below), their suggestions open at once.
  - A key that takes a section or a table of names, such as a driver's
    `params` or the mesh's `subscribe`, writes `name = { }` with the cursor
    between the braces, and a key that takes a list of sections, such as a
    plant's `actuators`, writes `name = [{ }]` with the cursor in the first
    entry's braces, as the examples write them. For a section and a list of
    sections, the suggestions of the keys of the section or entry open at
    once.
  - Where an `=` already follows the key at the cursor, choosing one changes
    the name only.
  - In `io.toml`, a driver's `params` offers the settings of the driver that
    its entry names, as its hover lists them (§12.2).
  - A key that the section gives already is left out, except the key at the
    cursor. In an entry of a list, only the keys of that entry count, so each
    `[[resource.tasks]]` entry offers `name`, and each inline table of
    `actuators = [{ }]` an actuator's settings.
- **A value.** After a setting's `=`: a setting of fixed choices offers its
  values as the file writes them, each with what it means, such as `"peer"`,
  `"client"` and `"router"` for the mesh's `role`; a `true` or `false` setting
  offers `true` and `false`; and a setting whose default is one value offers
  that value, such as `"0.0.0.0:5200"` for the mesh's `listen`. The default is
  marked `default` and selected first. Choosing one writes it in place of the
  value at the cursor, after a space where the `=` has none.
- Nothing is offered in a comment, after the complete heading or entry of a
  line, inside a list's brackets other than in an inline table there, such as
  an entry of `actuators = [{ }]`, or on a line that TOML cannot read up to the
  cursor.
- The suggestions come from the language server. Another extension's
  suggestions for TOML files show beside them.

### 12.5 Comments in the examples

- The configuration files of the examples and tutorials carry comment lines
  written from the descriptions that the hover shows (owner, 10 December 2026,
  checklist G587 C: "comments in all examples and tuturials", and, with the
  hover in place, one line for the file and one for each section, "yes to all
  your suggestions"). They are every file that §12.2 names below `examples/`
  and below a library's `examples/` folder. A reader without the hover, on a
  device over SSH, in the Web IDE, on GitHub or in a support mail, still sees
  what the file and each of its sections are.
- **The file.** Its first line names the file, says what it is and links its
  reference page:
  `## runtime.toml: the runtime's settings. Reference: https://johannespettersson80.github.io/trust-platform/reference/config/runtime-toml/`.
- **A section.** Directly above the first heading of each section that the
  file's description describes, one short line, of at most 100 characters, says
  what the section is: the first sentence of its description, which ends with a
  period where the description goes on after a colon. Above `[runtime.web]` it
  is `## The built-in web server.`. A section that later headings repeat, an
  entry of a list of sections or a section below one, such as each
  `[[resource.tasks]]` or each driver's `[io.drivers.params]`, has the line
  above its first heading only. A section that the user names, such as
  `[tasks.Fast]` in `trust.toml`, has the line of the table that holds such
  sections, above the first of them. A heading that the description does not
  describe has none. A description whose first sentence is too long for the
  line is shortened at its source, which the hover shows as well.
- No line describes a single setting: the hover and the reference page do.
- The lines that begin with `##` are written from the descriptions: a test
  fails while an example's lines differ from what the descriptions give, and
  the same code rewrites them. Every other comment stays as it is written,
  above the section's line where it stands above a heading.

### 12.6 Names of program variables

- Some settings name a variable of the program, and VS Code links such a name
  to the variable's declaration (owner, 10 December 2026, checklist G589: "yes
  to all your suggestions", on the proposal that a variable that a
  configuration file names "shows its Structured Text declaration on hover,
  goes to it, is underlined where the program declares no such variable, and
  follows a rename of the variable"). The settings are:

  | File | Setting | What the name names |
  | --- | --- | --- |
  | `io.toml` | `tag` of each entry of `mappings` in the `params` of an `mqtt` driver, also named `mqtt-tcp`: `[io.params]` under `driver = "mqtt"`, or an entry of `[[io.drivers]]` | a variable that a program instance declares, by the instance's name and its own: `MainInstance.Green` (specification 32 §5) |
  | `runtime.toml` | each text of `publish` in `[runtime.mesh]` | a variable, or a member or an array element below one: `TempA`, `Main.Tank.Level`, `Main.Levels[2]` |
  | `runtime.toml` | each value of `subscribe` in `[runtime.mesh]`, the variable that takes the other runtime's value; the name before it, `"Plant-1:TempA"`, is the other runtime's | a variable, or a member or an array element below one, as in `publish`, that is no constant: `RemoteTemp`, `Main.Tank.Level`, `Main.Levels[2]` (specification 11, "Data sharing") |
  | `runtime.toml` | `path` of each `[[runtime.web.hmi.write]]` rule, without the spaces around it, which the runtime ignores; in a path that ends with `.*`, the part before it, whose points the rule covers; a path with a `:` names another runtime's value and is not read here | a point that the runtime HMI writes, as an HMI binding's path names it: a global variable, a program instance, or a variable, a member or an array element below one; before `.*`, also a namespace (specification 39 §7 item 2, §12.8): `Loop.Setpoint`, `Loop.Tuning.*` |
  | `runtime.toml` | `variable` of each `[[runtime.observability.alerts]]` alert, without the spaces around it, which the runtime ignores | a value that the historian records, by the name that the historian gives it: a global variable, `Instance.Variable`, a member or an array element (specification 11, "Runtime historian recording and export contract"): `Main.Temp`, `Main.Timer.ET`, `Main.Levels[1]` |
  | `runtime.toml` | `producer_instance`, and each text of `producer_instances`, in `[runtime.openot]` | a function block instance that a program instance declares, by the instance's name and its own: `Main.OotProducer` (specification 27 §12.1) |
  | `opcua_client.toml` | `var` of each entry of `points` | a global variable, by its name, which may begin with `global.`: `conveyor_speed` or `global.conveyor_speed` |
  | `ads.toml` | `var` of each entry of `points` | a global variable, by its name: `line1_temp` |
  | `simulation.toml` | each text of `command_sources` and of `feedback_targets` of a `[[plants]]` plant that is no address, which begins with `%`, and no `pid:` target; a text that is no path of names, such as `Main.Levels[1]`, is the runtime's to refuse (§12.3) and is not read here | a variable of the program that holds a number, by its path as `publish` names a variable, but without an array element: `Main.Command`, `gCommand`, `GVL_IO.lrPumpCommand`, `Main.Valve.Position` (specification 46 §13.1, §13.2) |
  | `simulation.toml` | the path after `pid:` in a text of `feedback_targets` | an instance of the Control library's `PID`, whose measurement the plant gives: `pid:Main.TIC101` (specification 46 §13.2) |
  | `trust.toml` | each text of `writes` of a service, `[services.<name>]` | a variable that the service may write, by its path as `publish` names a variable: `Recipe.target`, `Line.Tank.Level`, `Main.Levels[2]` (specification 48 RU-63) |

- A variable is named as the runtime names it (specification 10 §11.1.2): a
  global by its name, `TempA`, or a program instance's variable by the
  instance's name and the variable's, `Main.Speed`. In `publish`,
  `subscribe` and a service's `writes`, where no global has the name, a
  variable's name alone names the
  variable of that name of the one program instance that declares one; an MQTT
  `tag` always names the instance. A program instance has the name that the
  configuration gives it, `Main` in `PROGRAM Main WITH Fast : MainProgram;`;
  in a project without a configuration, each program runs under its own name
  (specification 10 §11.1.3). A member follows with its name,
  `Main.Tank.Level`, and an array element with its index within the declared
  bounds, `Main.Levels[2]` for `Levels : ARRAY[1..3] OF REAL`. Names are
  compared without regard to case (IEC 61131-3 §6.1.2). The historian,
  though, compares an alert's `variable` with the names that it records with
  letter case counting (specification 11), so such a `variable` that differs
  from them only in case is underlined, while its hover and Go to Definition
  find the variable.
- **Hover.** Hovering such a name shows what hovering the variable's
  declaration in its source shows, over the whole name. Hovering the setting's
  key still describes the setting (§12.2).
- **Go to Definition** on such a name opens the source at the declaration of
  the variable or member that it names; for an array element, at the array's
  declaration. In a write rule's `path` that ends with `.*`, the name is the
  part before it, and so for the hover and a rename.
- **Rename and Find All References.** Renaming in the program's sources what
  such a name names, a global variable, a namespace, a program instance (in a
  project without a configuration, a program), a variable or a member,
  renames it in the name as well, part by part, and changes no other byte of
  the file: renaming `Level`, the output of `FUNCTION_BLOCK Tank`, to `Height`
  changes `Main.Tank.Level` to `Main.Tank.Height` and `Main.Tanks[2].Level` to
  `Main.Tanks[2].Height`; renaming the program instance `Main` to `Line1`
  changes `Main.Speed` to `Line1.Speed` and a plant's `pid:Main.TIC101` to
  `pid:Line1.TIC101`, and leaves `Speed`, a variable's name alone; renaming
  the global `conveyor_speed` to `belt_speed` changes
  `global.conveyor_speed` to `global.belt_speed`. Find All References lists
  each such part beside the program's own references. A part counts where Go
  to Definition follows its name and the part names what Go to Definition
  finds from the place in the source where the rename or Find All References
  starts; the name is read against the program as it is before the rename. So
  a name stays as it is where it names nothing, or names what its setting does
  not name, such as a member in an MQTT `tag`, and so does the key of a
  `subscribe` entry, the other runtime's name. The files are those of the
  table above in the runtime project that holds the source, the nearest
  folder above it that holds `runtime.toml` or whose `bundle` folder holds
  one, and in each workspace folder's runtime project (the workspace folder,
  else its `bundle` folder, §6.7), each as the editor holds it where it is
  open.
- **Underline.** A name that names no variable as its setting names one is
  underlined, and Problems lists it from truST with the code
  `config.variable` and a message that says why:
  - as an error where the runtime refuses to start with it, or fails its
    first scan: an MQTT `tag` (specification 32 §5), a point's `var` in
    `opcua_client.toml` and `ads.toml`, and a producer of `[runtime.openot]`,
    which the runtime reads after each scan (specification 27 §12.2); a
    plant's command source or feedback target, with which the plant faults
    at its first publish (specification 46 §13.2); and a text of a service's
    `writes`, with which the build refuses the project, so that it never runs
    (specification 48 RU-63);
  - as a warning where the runtime runs and leaves the name out: a text of
    `publish`, which it does not publish, and a value of `subscribe`, which
    takes no value. The warning's message ends `The runtime leaves it out.`
  - as a warning, a write rule's `path`, which then covers no point, so that
    no control writes through it: the message ends `The rule covers no
    point.`; and an alert's `variable`, which the historian then does not
    compare, so that the alert never fires: the message ends `The alert never
    fires.`
  - as a warning, a value of `subscribe` that names a constant, or a member or
    an element of one, for which the runtime refuses each sample as it refuses
    a write to a constant (specification 11, "Data sharing"): `` `Main.Limit` is
    a constant: the runtime refuses each sample for it. ``. Go to Definition and
    the hover still lead to the constant's declaration.

  The messages, with the name as the file writes it and its leading part as far
  as it names something:
  - a first name that names nothing: ``The program declares no global variable
    `line1_tmp`.`` for a point's `var`, or ``The program declares no namespace
    `Utilty`.`` where a name follows it; ``The program has no program instance
    `Mian`.`` for a `tag` and a producer; ``The program declares no variable
    `Speedd`.`` for `publish`, `subscribe`, a service's `writes` and a
    plant's command source or feedback target, also after `pid:`; ``The program declares no global
    variable, program instance or namespace `Lop`.`` for a write rule's `path`
    and an alert's `variable`. A producer of one name: ``A producer names a
    function block instance of a program instance, as
    `Program.Instance`.`` A `tag` of one name that exactly one program
    instance declares as a variable, as the runtime's refusal says
    (specification 32 §5): `` `Speed` leaves out its program instance: write
    `Main.Speed`. ``; a `tag` of another single name, or a text that is no
    path, such as `Main..Speed`: ``An MQTT tag names a program instance's
    variable, as `Instance.Variable`.``; in another setting, a text that is no
    path has the message of a first name that names nothing;
  - in `publish`, `subscribe` and a service's `writes`, a variable's name
    alone that more than one program instance declares: ``More than one program instance declares
    `Mode`: `Backup.Mode`, `Main.Mode`.``, the instances in order of name;
  - a later name that names nothing: ``Program instance `Main` has no variable
    `Sped`.``, ``Namespace `Utility` has no `Presure`.``, or below a variable
    `` `Main.Tank` has no member `Lvl`. ``; a temporary variable, which no
    instance holds, is no variable here;
  - an index outside the array's declared bounds, with another number of
    indices than the array has dimensions, or after what is no array:
    `` `Main.Levels` has no element `[4]`. ``;
  - a name of something other than its setting names: `` `TempA` is a global
    variable; an MQTT tag names a program instance's variable, as
    `Instance.Variable`. ``, `` `Main.Speed` is a variable of a program
    instance; a point's `var` names a global variable. ``, `` `Utility` is a
    namespace; `publish` names a variable. ``, and so for `subscribe`;
    `` `Utility` is a namespace; a write rule's `path` names a point, or with
    `.*` the points below one. ``; `` `Main` is a program instance; an alert
    names a value that the historian records. ``; `` `Main.Line.Producer` is a
    member; a producer names a function block instance of a program instance, as
    `Program.Instance`. ``; `` `Utility` is a namespace; a plant takes a
    variable. ``; `` `Utility` is a namespace; a service writes a variable of
    an elementary type, an enumeration or a subrange. ``; and after `pid:`, `` `Utility` is a namespace; `pid:` names an
    instance of the Control library's `PID`. ``. What a name names is said as a
    namespace, a global variable, a program instance, a variable of a program
    instance, a member, a member of an array element, or an array element;
  - a name of an instance of a program, a function block or a class, which
    holds no value of its own (specification 44 §13.3): `` `Main.P101` is an
    instance of `Pump`, which holds no value of its own. ``, but not in a write
    rule's `path`, where an instance is a point whose method commands the
    rule's role governs (specification 39 §21.2); and a producer that names a
    variable that is no function block instance: `` `Main.Speed` is no
    function block instance; a producer names a function block instance of a
    program instance, as `Program.Instance`. ``;
  - a plant's command source or feedback target that names a variable whose
    value the plant does not convert to a number or from one (specification 46
    §13.1, §13.2), such as a string, a time, an enumeration's value, a structure
    or an array: ``A plant converts only a `BOOL`, an integer, a bit string,
    `REAL` or `LREAL`, and `Main.Label` is none.``; after `pid:`, what is no
    instance of the Control library's `PID`, as the runtime tells it (an
    instance of `Control.PID` or of a block derived from it, or of a block named
    `PID` with the members `ParametersValue` and `StateValue`), such as a
    variable, a program instance or an instance of another block:
    `` `Main.Speed` is no instance of the Control library's `PID`. ``; and an
    instance of the Control library's `PID` without the members that hold the
    measurement, from a library older than the plants' extension:
    `` `Main.TIC101` is a `PID` without the simulation members `HeldMeasurement`
    and `MeasurementHeld`. ``;
  - a text of a service's `writes` that the build refuses beyond a name that
    names nothing (specification 48 RU-63; specification 44 §5.14):
    - a constant, or a member or an element of one, which no write changes
      (IEC 61131-3 §6.5.4): `` `Main.Limit` is a constant: the build refuses
      a service that writes it. ``;
    - a value that a service's write cannot give as one value, whose type,
      through any alias, is a structure, a union, an array, a reference, a
      pointer or an interface: `` `Main.Recipe` is a structure; a service
      writes a variable of an elementary type, an enumeration or a
      subrange. ``, with a union, an array, a reference, a pointer or an
      interface named in its place;
    - a variable that the service gives again: `` `[services.recipe]` writes
      this variable already, as `Main.target`. ``; and one that a service
      before it gives: `` `[services.recipe]` writes this variable already,
      as `Main.target`: a variable has one service that writes it. `` Two
      texts give one variable where they name the same variable, member or
      element, so that `MAIN.TARGET` gives `Main.target`, and where they
      name two values in the backing of one `STRUCT OVERLAP` that lie at the
      same place and are of the same type, which share their storage
      (specification 02 §3.6), whichever members and elements reach them, as
      the build tells variables apart by their place and their type, one type
      for each layout and meaning (specification 48 RU-63). A member of the
      overlap lies at its relative address; below it, a structure's field
      lies where `SIZEOF` lays it out, and an array's element at its position
      in row-major order times its element type's `SIZEOF` (specification 29
      §1): in a `STRUCT OVERLAP` that holds `words AT %B0 : ARRAY[0..1] OF
      WORD` and `tail AT %B2 : WORD`, `frame.words[1]` and `frame.tail` give
      one variable. A `BOOL` in the backing, a member of the overlap at a bit
      address or a byte address or a structure's field there, takes its bit
      of its byte, a type of its own apart from an array's `BOOL` element,
      which fills its byte (specification 02 §3.6, specification 44 §5.8):
      `flag AT %X40.0 : BOOL` and `flags[0]` of
      `flags AT %B40 : ARRAY[0..1] OF BOOL` give two variables, and
      `whole AT %B41 : BOOL`, `bit AT %X41.0 : BOOL` and the first `BOOL`
      field of a structure at `%B41` one. A union's
      variants are variables of their own (specification 02 §3.7). The
      running program holds each of them, one after another where a
      structure of them would hold them (specification 44 §5.8), and so
      does a backing: a union's variant lies there at that place, and a
      union there takes the bytes of all its variants, more than its
      `SIZEOF`, the largest variant's, in a structure and as an array's
      element too. With `Cell : UNION count : INT; level : INT;
      END_UNION`, `a AT %B0 : Cell` and `b AT %B0 : Cell`, `frame.a.count`
      and `frame.b.count` give one variable, and `frame.b.level` lies at
      byte 2, apart from `frame.a.count`; a `WORD` after a `Cell` in a
      structure lies 4 bytes after its start, and element 1 of an
      `ARRAY[0..1] OF Cell` 4 bytes after element 0.
      (14 December 2026, checklist G696: the editor told such values apart by
      the shapes of their paths, and compared only members at one relative
      address and the same member or element below two of them; a union's
      variant in a backing had no place there, so two members of one union
      type at one address were told apart by their names.) The
      services are read in the order in
      which the file first names each, by a heading or a key, and each
      `writes` in its order, as the build reads them: after
      `services.first.heartbeat`, `services.second.writes` and then
      `services.first.writes`, `first`'s writes come before `second`'s. The
      later text is underlined; a text that the build refuses for another
      reason is not compared;
    - a text that the build does not read as a path, such as one with a
      space in a name (`Main. target`), has the message of a first name that
      names nothing;
  - not a write rule's `path`, a plant's command source or feedback target,
    nor a text of a service's `writes`, that goes on to a property of the
    instance of a function block or a class (`Main.V1.Setpoint`): the runtime
    HMI writes, a plant reads and writes, and a service writes a property that
    the program keeps as an alias of a variable (specification 39 §7 item 2;
    specification 44 §5.8, whose name lookup finds such an alias), and the
    editor does not tell such an alias from a property that computes its
    value. A rename of what the steps before the property name renames them
    there too;
  - not a producer that names the hidden `OotProducer` that the compile
    session gives a program with a variable that has an OpenOT attribute
    (specification 27 §10.3), such as `Filler.OotProducer`, though no source
    declares it: it has no hover and goes nowhere, and a rename of the program
    instance renames it there too. `OotProducer` of a program without such a
    variable is underlined as a name that names nothing: ``Program instance
    `Main` has no variable `OotProducer`.``;
  - an alert's `variable` that names a value but no name that the historian
    records with a number (specification 11): ``The historian records
    `Main.Mode` as text, which an alert does not compare.`` for a string, a
    character or an enumeration's value; in `allowlist` mode, where no
    `include` entry records it, each entry read as the runtime decodes it, also
    one written with an escape, ``No `include` entry records `Main.Speed`.``;
    ``Letter case counts: the historian names it `Main.Speed`.``; for a
    structure, an array or another variable whose values the historian names
    below it ``The historian names the values below `Main.Recipe` by their own
    names, such as `Main.Recipe.Temp`.``; otherwise ``The historian does not
    record `Main.Target`.``. Each ends `The alert never fires.` These are told
    only where the editor lists the names that the historian records: not while
    `mode` names no mode, nor in a program that holds more than 100,000 values
    (see Patterns).

  A program's `VAR_GLOBAL` is a global, named by its own name, as the runtime
  lifts it into the global table (specification 10); a namespace's global is
  named below its namespace, `Utility.Pressure`, as it keeps its qualified
  name, and so is the `VAR_GLOBAL` of a program that a namespace declares:
  `Cell.Shared`, not `Shared`, for `PROGRAM Filler` in `NAMESPACE Cell`. The
  underline follows the program: it comes and goes as the sources
  change, an open source as it is typed. An empty text is not underlined, nor
  is a name of a file in a folder whose program the editor does not analyse.
  It is not the runtime's refusal of the file's text (§12.3), and both show
  where both apply.
- **Patterns.** Four lists of `runtime.toml` hold glob patterns over the
  names of the program's variables, in which `*` stands for any text, `?` for
  one character and `[...]` for one of a set (owner, 10 December 2026, checklist
  G589, the proposal that a pattern shows its matches on hover and a pattern
  that matches nothing is underlined). The runtime compares letter case in
  them, so `main.speed` does not match `Main.Speed`:

  | Setting | The names that its patterns match |
  | --- | --- |
  | `expose` in `[runtime.opcua]` | the variables that the OPC UA server can publish: each global by its name and each variable of a program instance as `Instance.Variable`, but no instance of a function block or a class, no hidden variable (specification 10 §4.8) and no variable of a type that the server does not publish (specification 11, "OPC UA server surface, security, and cold start") |
  | `expose` in `[runtime.ads_server]` | the globals that the ADS server can publish, each as `global.Name`, or `<namespace>.global.Name` with a `symbol_namespace`, and by its name alone, but no instance and no global of a type that the server does not publish, a `STRING` declared longer than the file's `max_string_bytes` among them (specification 11, "ADS server runtime publication and lifecycle") |
  | `writable` in `[runtime.ads_server]` | the globals that the patterns of `expose` publish, named as there |
  | `include` in `[runtime.observability]` | the variables that the historian can record: each global by its name and each variable of a program instance as `Instance.Variable`, a structure and an instance of a function block or a class by each of its members (`Main.Recipe.Temp`, `Main.Timer.Q`), and an array by each of its elements, named by its declared subscripts (`Main.Levels[1]`), each of a type that the historian records (specification 11, "Runtime historian recording and export contract"); an entry that equals a name records it, though as a pattern its `[1]` matches only the character `1` |

  A name is the variable's as its declaration writes it, as the runtime names
  it; the server's limit on how many it publishes, `max_nodes` or
  `max_symbols`, does not count here.
  - **Hover.** Hovering a pattern shows how many names it matches, then those
    names, one on each line and in the order of their names: **Matches 3 of
    the 12 variables that the OPC UA server can publish**, then `Main.Level`,
    `Main.Speed` and `Pressure`. The ADS server's names are listed as it
    publishes them, `global.Level`. The hover lists at most 20 names and then
    says how many more the pattern matches. Hovering the setting's key still
    describes the setting (§12.2). The historian records every variable while
    `mode` is `all`, its default, and `include` chooses what it records only
    in `allowlist` mode: in `all` mode the hover of an `include` entry ends
    with ``While `mode` is `all`, the historian records every variable:
    `include` chooses what it records only in `allowlist` mode.``
  - **Underline.** A pattern that matches no name is underlined as a warning,
    and Problems lists it from truST with the code `config.pattern`:
    ``No variable that the OPC UA server can publish matches `Main.Spd*`: the
    server publishes nothing for it.``, ``No global that the ADS server can
    publish matches `global.Lvl`: the server publishes nothing for it.``, or
    ``No global that `expose` publishes matches `global.Setpont`: it makes
    nothing writable.``, or ``No variable that the historian can record
    matches `Main.Lvl*`: the historian records nothing for it.`` Where a name
    matches it when letter case is ignored, the message ends with the first
    such name: `` Letter case counts: `Main.Speed` differs from it only in
    case.`` An `include` entry is underlined only in `allowlist` mode, where
    it chooses what the historian records.

  A text that is no glob pattern, such as `Main.[`, is neither listed nor
  underlined here: the runtime refuses the file (§12.3); nor is a pattern of
  `writable` while a pattern of `expose` is no glob pattern, nor a pattern of
  the ADS server while its `max_string_bytes` is no whole number from 1, which
  the runtime refuses. A pattern that
  the file writes with an escape or as a multi-line string, such as
  `"global.\u0054empA"`, which the runtime reads as `global.TempA`, is neither
  listed nor underlined, as its text in the file is not the pattern, but it
  counts as the runtime reads it: such a pattern of `expose` publishes its
  globals to `writable`. A pattern that
  holds a `%`, which only the name of a directly represented variable such as
  `%IX0.1` holds (IEC 61131-3 §6.5.5, Table 16), is neither listed nor
  underlined either: the editor does not list those variables. Nor is an
  `include` entry where the program holds more than 100,000 values, counting
  the value of each variable, member and element, each element as one at
  least, such as one of a structure without members, and each instance of a
  function block or a class: the editor does not list so many, so that a
  large array, or a bound mistyped as one, does not hold it up. An empty
  text is not underlined, nor is a pattern of a file in a folder whose program
  the editor does not analyse. The hover and the underline follow the
  program, as a name's do.
- The program is what the editor analyses for the project, its sources and
  libraries, with the text of each open source as it is typed. A name that
  names nothing of the program shows no variable's hover and goes nowhere.

### 12.7 Settings tables of the reference pages

- The reference pages of `runtime.toml` list every setting of the file in
  tables written from the descriptions that the hover shows (§12.2), so that a
  page and the hover cannot disagree (16 December 2026, checklist G591: the
  page had fallen behind the runtime, with settings that it did not list, such
  as all of `[runtime.realtime]`, and paths, defaults and rules that the
  runtime does not have). The pages are its reference page and Runtime Cloud
  Profiles (`docs/public/reference/config/runtime-cloud.md`), which holds the
  sections of `[runtime.cloud]`.
- Each section of the file has one table, below its heading on one of the
  pages: every table below the file's top level, such as `[runtime.tls]`, and
  the entries of a list of tables, such as `[[resource.tasks]]`, named
  `resource.tasks[]`. Sections that have the same settings, such as the
  `postgresql`, `timescaledb` and `sqlserver` sections of
  `[runtime.openot.persistence]`, may share one table. A table of names, such
  as the mesh's `subscribe`, is a setting, not a section.
- A table has the columns Setting, Kind, Default and Description, and a row
  for each setting of the section, in the order of their names, as the hover's
  **Settings** list them: the setting's name; its kind, as the hover names it;
  `required` where the section must give the setting, else its default as the
  hover's **Default** line gives it, without the closing full stop of a default
  of one sentence, or `—` where the description gives none; and its
  description without its default, followed for a setting of fixed choices by
  **Values**, each value as the file writes it with what it means and its
  other spellings. A section within the section is a row too, and has a table
  of its own.
- A table stands between the lines `<!-- settings: <section> -->` and
  `<!-- /settings -->`, which the page does not show; the first names each
  section that shares the table. Everything else on the pages is written by
  hand: what a section is for, rules between settings, and examples.
- A test of the language server keeps the tables: it fails while a table
  differs from what the descriptions give, while a section of the file has no
  table or more than one, while a table names a section that the file does
  not have, and while sections that share a table have different settings.
  The same code writes the tables when `TRUST_WRITE_REFERENCE_TABLES` is set.
