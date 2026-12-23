// The slice of the Rust view-model contract that the new panel draws: the toolbar,
// the frames, the connection pills, the devices, the links, the mesh buses, the inspector and the
// runtime's context menu. The names and the enum spellings are Rust's
// (`crates/trust-devices/src/view/types/`); every value is drawn as given and never recomputed in
// TypeScript. Only the fields the panel reads are mirrored here; fields that
// the small test views omit are optional.

import type { FieldOption } from "./formTypes";
import type { AddDialog } from "./addTypes";
import type { SearchOptions, Shelf } from "./shelfTypes";

/** The whole panel, as far as the shell mirrors it. */
export interface DevicesView {
  /** The version of this contract. */
  schema_version: number;
  /** When Rust built the view. */
  generated_ms: number;
  /** The toolbar's own actions, such as `Add`. */
  toolbar: Toolbar;
  /** The project that the panel shows, and the others of the workspace. */
  project: ProjectBar;
  /** The strip under the canvas. */
  summary: Summary;
  /** A state that the user must know first. */
  banner?: Banner;
  /** The issues of the project. */
  issues: Issues;
  /** The protocol filter. */
  filter: Filter;
  /** The search, as Rust applied it. */
  search: SearchEcho;
  /** The networks and the computers on them. */
  networks: Network[];
  /** The computers with their runtimes. */
  computers: Computer[];
  /** The devices that are items of their own. */
  devices: Device[];
  /** The proven and configured links. */
  links: Link[];
  /** The mesh buses. */
  mesh: MeshBus[];
  /** The systems that several runtimes use. */
  shared: SharedCard[];
  /** The lines between two runtimes. */
  peers: PeerWire[];
  /** What stands around this computer and is not on the canvas yet. */
  shelf: Shelf;
  /** The options of the search, while they are open. */
  search_options?: SearchOptions;
  /** What can be added. */
  add: AddDialog;
  /** The list view. */
  list: ListView;
  /** What to do first, while there is nothing to show. */
  empty?: EmptyPlant;
}

/** The first steps, while no project is open and no runtime is known. */
export interface EmptyPlant {
  title: string;
  text: string;
  choices: { title: string; text: string; symbol: ItemSymbol; action: Action }[];
}

/** What an item is, for its symbol. */
export type ItemSymbol =
  | { kind: "runtime"; icon: Runtime["icon"] }
  | { kind: "computer"; chip: boolean }
  | { kind: "protocol"; protocol: string };

/** The project that the panel shows. */
export interface ProjectBar {
  name: string;
  root: string;
  choices: { name: string; root: string; selected: boolean }[];
}

/** The protocol filter: every protocol of the plant and whether the user hides it. */
export interface Filter {
  protocols: { id: string; label: string; count: number; hidden: boolean }[];
  lines: { text: string; tone: Tone }[];
}

/** The search that Rust applied, and how many items match. */
export interface SearchEcho {
  query: string;
  placeholder: string;
  matches: number;
  /** The answers, the best first. */
  hits: Hit[];
}

/** An answer of the search. */
export interface Hit {
  item: string;
  name: string;
  /** Where it is. */
  place: string;
  symbol: ItemSymbol;
  /** What matched, when it is not the name. */
  because?: string;
}

/** A network, and the computers on it. */
export interface Network {
  id: string;
  label: string;
  computers: string[];
}

/** One protocol of one runtime: the line from its card and the devices at the line's end. */
export interface Branch {
  id: string;
  protocol: string;
  /** The word on the line's chip. */
  label: string;
  /** The connection that a click on the line shows, when the branch has one. */
  connection?: string;
  wire: Wire;
  cards: Card[];
  /** Whether the devices are wired one after the other. */
  chain: boolean;
  /** What the devices say together. */
  summary: Pill;
  /** Whether the branch starts folded. */
  folded: boolean;
}

/** A device's card. */
export interface Card {
  /** What a click on it shows. */
  item: string;
  connection: string;
  protocol: string;
  name: string;
  address?: string;
  state: Pill;
  /** The reason, for a device that needs attention. */
  note?: string;
  marks: Mark[];
  wire: Wire;
  dimmed: boolean;
  hidden: boolean;
}

/** How a line is drawn. */
export interface Wire {
  proven: boolean;
  live: boolean;
  tone: Tone;
  arrow: ArrowAt;
  secure: boolean;
}

/** What a runtime offers to others. */
export interface Service {
  item: string;
  protocol: string;
  /** Its short name on the card. */
  label: string;
  /** Its full name. */
  name: string;
  state: Pill;
  marks: Mark[];
  dimmed: boolean;
  hidden: boolean;
}

/** A system that several runtimes use, drawn once. */
export interface SharedCard {
  card: Card;
  wires: { runtime: string; connection: string; protocol: string; label: string; wire: Wire }[];
}

/** A line between two runtimes. */
export interface PeerWire {
  id: string;
  from: string;
  to: string;
  connection: string;
  protocol: string;
  label: string;
  wire: Wire;
}

/** A free place of the canvas, and what can be added there. */
export interface Slot {
  /** What the place is, for its tooltip: `Add a runtime on Filling line`. */
  label: string;
  /** What goes there, in a word: `Runtime`. */
  word: string;
  /** One runs at a click, several open a menu. */
  actions: Action[];
}

/** The switch that shows every free place. */
export interface EditSwitch {
  /** `Edit`. */
  edit: string;
  /** `Done`, while they are shown. */
  done: string;
  /** What it does. */
  help: string;
}

/** The toolbar: what it adds and finds, and the words of its switches. */
export interface Toolbar {
  /** `+ Add`. */
  add: Action;
  /** `Search for devices`. */
  discover: Action;
  /** The free place after the last computer. */
  slot: Slot;
  /** The switch that shows every free place. */
  edit: EditSwitch;
  /** The `Topology`/`List` switch's two words (specification 25 §5.11). */
  view_switch?: ViewSwitch;
}

/** The `Topology`/`List` switch: the word of each view. */
export interface ViewSwitch {
  /** `Topology`. */
  topology: string;
  /** `List`. */
  list: string;
}

/**
 * An action that an item offers. The panel draws the fields below and posts the whole action back
 * unchanged; the webview reads `op` only to choose the pane a choice opens, and to send the login of
 * `Create route` with its own action.
 */
export interface Action {
  /** Stable within the item, such as `add`. */
  id: string;
  /** The button's text. */
  label: string;
  /** Whether it can be chosen. */
  enabled: boolean;
  /** Why it cannot; always present when `enabled` is false (specification 25 §5.1 and §5.4). */
  reason?: string;
  /** How strongly it is drawn. */
  emphasis: Emphasis;
  /** The confirmation of a two-step action. */
  confirm?: Confirm;
  /** What choosing it does. */
  op: Op;
}

/**
 * What choosing an action does: Rust's action, a search request, a VS Code call, or a view
 * change. A search's `request` is the `trust-lsp.devicesSearch` body that Rust gives (specification 25 §2).
 */
export type Op =
  | { kind: "rust"; action: string; payload: unknown }
  | { kind: "search"; request: unknown }
  | { kind: "host"; effect: { kind: string } }
  | { kind: "ui"; ui: UiOp }
  | { kind: "followed"; first: Op; then: Op };

/** How strongly an action is drawn. */
export type UiOp =
  | { kind: "focus"; item: string }
  | { kind: "open"; pane: PaneRequest }
  | { kind: "close_inspector" }
  /** Reads every runtime again now. */
  | { kind: "refresh" }
  /** Shows the item's settings, and the setting `find` in them. */
  | { kind: "settings"; item: string; find?: string };

/** The pane that an action opens. */
export type PaneRequest =
  | { kind: "add"; runtime?: string; host?: string }
  | { kind: "form"; form: string }
  | { kind: "search_options" }
  | { kind: "filter" }
  | { kind: "issues" }
  | { kind: "browse"; request: Record<string, unknown> }
  /** The window that sets up a simulated plant; without `plant` it adds one. */
  | { kind: "plant"; runtime: string; plant?: string };

export type Emphasis = "primary" | "secondary" | "danger" | "quiet";

/** The second step of a two-step action. */
export interface Confirm {
  /** What happens. */
  text: string;
  /** The confirming button. */
  confirm: string;
  /** The cancelling button. */
  cancel: string;
}

/** One line of an inspector section. */
export interface Row {
  /** What the line is about. */
  label: string;
  /** Its value. */
  value: string;
  /** The value's tone, when it carries one. */
  tone?: Tone;
  /** Whether the value takes the whole width. */
  wide: boolean;
  /** The text that the copy button copies, when the line has one. */
  copy?: string;
}

/** A group of rows. */
export interface Section {
  /** The group's heading; the first section has none. */
  heading?: string;
  /** The rows. */
  rows: Row[];
}

/** The inspector of an item: every fact and every action of it. */
export interface Inspector {
  /** The path, such as `Devices & Connections / Runtime`. */
  breadcrumb: string;
  /** The word for the item's kind. */
  kind: string;
  /** The item's own name. */
  title: string;
  /** The item's state. */
  health?: Pill;
  /** One sentence beside the state. */
  about?: string;
  /** What is wrong, why, and what helps. */
  problem?: Problem;
  /** What the user does with the item most. */
  primary: Action[];
  /** The rest of its actions. */
  secondary: Action[];
  /** The few facts that matter most. */
  tiles?: Tile[];
  /** All other facts. */
  sections: Section[];
  /** The form that edits it. */
  edit?: string;
  /** Whether its settings can be edited here. */
  settings?: boolean;
  /** Whether its traffic can be read. */
  activity?: boolean;
}

/** What is wrong with an item, why, and what helps. */
export interface Problem {
  tone: Tone;
  title: string;
  text?: string;
  fix: Action[];
}

/** A fact that matters most, with what puts it into proportion. */
export interface Tile {
  label: string;
  value: string;
  note?: string;
  tone?: Tone;
}

/** A computer or a chip, drawn as a frame holding its runtimes. */
export interface Computer {
  /** Its identity. */
  id: string;
  kind: "computer" | "chip";
  /** Whether it is the one that the user sits at. */
  here: boolean;
  /** `This computer`, `Computer <IP>`, a configured label, or the chip name and address. */
  heading: string;
  /** The board, operating system and architecture, or the chip. */
  platform?: string;
  /** What stands beside its heading: its address and its platform. */
  caption: string;
  /** What says where its only runtime runs, under that runtime's name. */
  short: string;
  /** `Reachable` or `Unreachable`. */
  reachability: Pill;
  /** Every runtime on it. */
  runtimes: Runtime[];
  /** Its inspector: every fact and every action of the computer. */
  inspector: Inspector;
  /** The free place beside its runtimes. */
  slot?: Slot;
  /** How this computer reaches it, when anybody was asked there. */
  route?: Route;
  /** Whether the search dims it. */
  dimmed?: boolean;
  /** Whether the filter hides it. */
  hidden?: boolean;
}

/** How this computer controls another one. */
export interface Route {
  /** What carries the control connection, such as `TLS`. */
  label: string;
  /** `Connected`, `Reachable`, how many runtimes answer, or why none does. */
  word: string;
  /** How its line is drawn. */
  wire: Wire;
}

/** A runtime card. */
export interface Runtime {
  /** Its identity. */
  id: string;
  /** Its name. */
  name: string;
  /** What it runs on, for its symbol. */
  icon: "simulator" | "computer" | "chip";
  /** Its state. */
  state: Pill;
  /** Whether its program was started: it runs, is held, or stopped on a fault. */
  started: boolean;
  /** The time of its last cycle, while it runs. */
  cycle?: string;
  /** Where it is reached. */
  address?: string;
  /** Which file of its project has a mistake that belongs to no single device. */
  mistake?: string;
  /** Whether Run and Debug use it. */
  run_target: boolean;
  /** What stands under its name whatever is around it. */
  sub?: string;
  /** The container that it runs in, when the canvas draws no frame for it. */
  container_chip?: string;
  /** What to do next while it has no device. */
  empty_hint?: { title: string; text: string };
  /** Its connections. */
  connections?: Connection[];
  /** The wiring under its card. */
  branches: Branch[];
  /** What it offers to others. */
  services: Service[];
  /** The one step that comes next, which the card itself offers. */
  next?: Action;
  /** Its inspector: every fact and every action of the runtime. */
  inspector: Inspector;
  /** Its right-click menu. */
  context_menu?: Action[];
  /** The free place under its devices. */
  slot: Slot;
  /** Whether the search dims it. */
  dimmed?: boolean;
  /** Whether the filter hides it. */
  hidden?: boolean;
}

/** A status word with its tone. */
export interface Pill {
  /** Whether it reports a live state. */
  live?: boolean;
  /** The word, such as `Running` or `Reachable`. */
  word: string;
  /** Its colour role. */
  tone: Tone;
}

/** The colour role of a status. */
export type Tone = "ok" | "warning" | "error" | "neutral" | "muted";

/** How an item is drawn: solid, dashed while not proven, or as a draft. */
export type Look = "normal" | "pending" | "draft";

/** A connection pill on its runtime. */
export interface Connection {
  /** Its protocol. */
  protocol: string;
  /** Its state in words. */
  state: Pill;
  /** The reason for the state. */
  detail?: string;
  /** Its identity. */
  id: string;
  /** The connection's own name. */
  name: string;
  /** The status dot. */
  dot: Tone;
  /** Whether the dot pulses. */
  live: boolean;
  /** The role word, such as `CLIENT`. */
  role_word: string;
  /** `draft` and `disabled`, exactly as the view gives them. */
  marks: Mark[];
  /** How the pill is drawn. */
  look: Look;
  /** Its inspector: every fact and every action of the connection. */
  inspector: Inspector;
  /** Whether the search dims it. */
  dimmed?: boolean;
  /** Whether the filter hides it. */
  hidden?: boolean;
}

/** A mark on a connection pill. */
export type Mark = "draft" | "disabled";

/** A device or system at the other end of a connection. */
export interface Device {
  /** Its identity. */
  id: string;
  /** What it is. */
  kind: DeviceKind;
  /** Its name. */
  name: string;
  /** What it presents, such as `MQTT broker`. */
  presents: string;
  /** Its status. */
  status?: Pill;
  /** Its inspector: every fact and every action of the device. */
  inspector: Inspector;
  /** Whether the search dims it. */
  dimmed?: boolean;
  /** Whether the filter hides it. */
  hidden?: boolean;
}

/** What a device card shows. */
export type DeviceKind = "external" | "shared" | "sub_device";

/** A link between two items. */
export interface Link {
  /** Its identity. */
  id: string;
  /** One end. */
  from: string;
  /** The other end. */
  to: string;
  /** Solid when proven, dashed otherwise. */
  proven: boolean;
  /** Its tone. */
  tone: Tone;
  /** Where the arrow points. */
  arrow: ArrowAt;
  /** Whether it shows a lock. */
  secure: boolean;
  /** Its status and detail on hover. */
  hover_text?: string;
  /** Whether the search dims it. */
  dimmed?: boolean;
  /** Whether the filter hides it. */
  hidden?: boolean;
}

/** Where a link's arrow points. */
export type ArrowAt = "from" | "to" | "none";

/** A mesh bus. */
export interface MeshBus {
  /** Its identity. */
  id: string;
  /** Its label, present only when the view gives one. */
  label?: string;
  /** Whether it is a draft. */
  draft: boolean;
  /** Its drops. */
  drops: MeshDrop[];
}

/** A drop of a mesh bus. */
export interface MeshDrop {
  /** The item it reaches. */
  item: string;
  /** Whether it is proven. */
  proven: boolean;
  /** Its tone. */
  tone: Tone;
  /** Its status and detail on hover. */
  hover_text?: string;
}

/** The summary strip. */
export interface Summary {
  /** The line, such as `1 computer · 2 runtimes · 3 connections · 2 running`. */
  text: string;
  computers: number;
  runtimes: number;
  connections: number;
  running: number;
  faults: number;
  warnings: number;
  /** `1 fault`. */
  faults_text: string;
  /** `2 warnings`. */
  warnings_text: string;
  /** Opens the issues list. */
  open_issues: Action;
}

/** The banner. */
export interface Banner {
  /** Its tone. */
  tone: Tone;
  /** Its text. */
  text: string;
  /** Its actions, such as `Retry` and `Open logs`. */
  actions: Action[];
}

/** The issues button and the list of every fault and warning (graph.rs `Issues`). */
export interface Issues {
  /** The button. */
  button: IssuesButton;
  /** The issues, grouped by item. */
  groups: IssueGroup[];
}

/** The issues button (specification 25 §5.11). */
export interface IssuesButton {
  /** Its text, such as `4 issues`. */
  text: string;
  /** Its tone. */
  tone: Tone;
  /** The faults. */
  faults: number;
  /** The warnings. */
  warnings: number;
}

/** The issues of one item. */
export interface IssueGroup {
  /** The item; absent for an issue of no shown item. */
  item?: string;
  /** The item's name. */
  item_name: string;
  /** Its issues. */
  issues: Issue[];
}

/** One fault or warning. */
export interface Issue {
  /** Its identity. */
  id: string;
  /** Its severity's word: `Fault`, `Warning` or `Info` (specification 25 §5.11). */
  severity_word: string;
  /** Its severity's tone. */
  severity_tone: Tone;
  /** The text. */
  text: string;
  /** What helps, or the reason. */
  detail?: string;
  /** `Show`. */
  show?: Action;
  /** The recovery action. */
  recovery?: Action;
}

/** The list: the plant as a table (specification 25 §5.13). */
export interface ListView {
  /** The columns, in their order. */
  columns: Column[];
  /** Every item, in the order of the canvas. */
  rows: ListRow[];
}

/** An item's row of the list. */
export interface ListRow {
  item: string;
  symbol: ItemSymbol;
  state: Pill;
  /** The text of each column that the item fills, by column key. */
  cells: Record<string, string>;
  /** Whether the search dims it. */
  dimmed: boolean;
}

/** A column of the list. */
export interface Column {
  /** The key of its cells. */
  id: string;
  /** Its heading. */
  label: string;
}

/** Which of the canvas and the list the toolbar's switch shows (specification 25 §5.11). */
export type PanelView = "topology" | "list";

/** What a browse pane shows (panes.rs `BrowseKind`). */
export type BrowseKind = "nodes" | "channels" | "expose" | "ads_tags";

/**
 * The choice of what the program uses of a device, which `trust-lsp.devicesBrowse` returns
 * (panes.rs `BrowseView`). What is used starts ticked; the webview keeps what the user changes
 * until `save`, what they search for and which groups are open.
 */
export interface BrowseView {
  /** Its identity, which the notices of its actions name. */
  id: string;
  /** What the user chooses here. */
  title: string;
  /** The device's name. */
  subtitle: string;
  kind: BrowseKind;
  /** Whether anything is still being read; the webview asks again until it is not. */
  loading: boolean;
  /** The accessible name of its close button. */
  close_label: string;
  /** What a tick means. */
  hint?: string;
  search?: SearchBox;
  /** The device's entries: one part, or one for each port of a `TwinCAT` controller. */
  parts: BrowsePart[];
  /** Reads a port that no part shows. */
  port?: PortInput;
  /** Why the device could not be asked at all. */
  error?: ErrorBox;
  /** Reads the device again, once it has answered. */
  again?: Action;
  /** Whether the new entries may be written. */
  write?: Toggle;
  /** Saves the choice, once there is something to choose. */
  save?: SaveButton;
}

/** A part of the choice (panes.rs `BrowsePart`). */
export interface BrowsePart {
  id: string;
  /** Its heading, where the device has several parts. */
  title?: string;
  /** What stands beside the heading, such as `12 variables`. */
  note?: string;
  nodes: TreeNode[];
  /** What stands in place of the entries. */
  empty_text?: string;
  /** What the user should know about the entries. */
  hint?: string;
  /** The way to a controller that does not know this computer yet. */
  route?: RouteHelp;
  error?: ErrorBox;
}

/** An entry of a device, or a group of them (panes.rs `TreeNode`). */
export interface TreeNode {
  /** Its key in the choice. */
  key: string;
  name: string;
  /** Its path on the device. */
  path: string;
  type_label?: string;
  /** Whether it can be changed. */
  access?: string;
  /** Whether it can be ticked. */
  selectable: boolean;
  /** The accessible name of its tick box. */
  select_label?: string;
  /** Whether the project uses it. */
  used: boolean;
  /** The variable of the program that it fills. */
  variable?: string;
  /** Why it cannot be ticked. */
  reason?: string;
  /** What is in the group. */
  children: TreeNode[];
  /** Whether the group is open before the user touched it. */
  unfolded?: boolean;
  /** The node that the next request names in its `open` when the user opens the group. */
  open?: string;
  /** What stands in the group instead of its entries. */
  note?: string;
}

/** The search box of a browse pane (panes.rs `SearchBox`). */
export interface SearchBox {
  placeholder: string;
  /** The text shown when nothing matches. */
  no_match: string;
  /** How many matches are shown at once. */
  most: number;
  /** The text shown when there are more. */
  more: string;
}

/** The field for a port that the pane does not show yet (panes.rs `PortInput`). */
export interface PortInput {
  /** The heading that opens it. */
  title: string;
  label: string;
  help: string;
  /** The usual ports with what runs there. */
  suggestions: FieldOption[];
  /** Reads the port, which it takes as its `port` value. */
  read: Action;
}

/** A field of a login that the pane asks for in place (panes.rs `LoginField`). */
export interface LoginField {
  id: string;
  label: string;
  secret: boolean;
}

/** The way to a `TwinCAT` controller that does not know this computer yet (panes.rs `RouteHelp`). */
export interface RouteHelp {
  title: string;
  text: string;
  /** The login of the controller's administrator. */
  fields: LoginField[];
  /** `Create route`. */
  create?: Action;
  /** The heading of the other way. */
  by_hand: string;
  /** The files that create the route on the controller itself. */
  files: Action[];
}

/** What went wrong and what helps (panes.rs `ErrorBox`). */
export interface ErrorBox {
  title: string;
  detail: string;
  /** The login that helps, which goes with the first action. */
  fields?: LoginField[];
  actions: Action[];
}

/** The button that saves the choice (panes.rs `SaveButton`). `{count}`, `{add}` and `{remove}` stand
 *  for the numbers. */
export interface SaveButton {
  /** What it does, with the keys `add` and `remove` and the switch `writable` as values. */
  action: Action;
  /** Why it cannot be pressed while nothing changed. */
  unchanged: string;
  /** Its text for one and for several new entries. */
  add: [string, string];
  /** Its text for one and for several entries that go. */
  remove: [string, string];
  /** Its text when both happen. */
  both: string;
}

/** A switch of a browse pane (panes.rs `Toggle`). */
export interface Toggle {
  label: string;
  /** What it applies to. */
  help: string;
}
