// The forms contract of the new panel: the form that Rust builds for a connection, for a
// `Runtimes` entry, or for the Add dialog.
// The names and the enum spellings are Rust's (`crates/trust-devices/src/view/types/panes.rs`);
// every value is drawn as given and never recomputed in TypeScript. A form writes the user's
// `io.toml`, so this mirrors exactly the JSON that `form.open` returns: `Form`, `FormSection`,
// `FormField`, `FieldKind`, `FieldOption`, `VisibleWhen`, `ListEditor`, `ListProperty`,
// `RuntimeRef` and `RuntimeChoice`; and the result of an action that
// `trust-lsp.devicesAct` answers:
// `ActReply`, `Notice`, `FieldError`, `PendingAction` and `Refresh` (mod.rs). An absent `Option`
// is omitted, so those fields are optional.

import type { Action, PaneRequest, Row, Tone } from "./types";

/**
 * A form, which `form.open` returns (panes.rs `Form`). Rust chooses the title, the sections and their
 * fields, and the buttons.
 */
export interface Form {
  /** Its identity, from protocol, runtime and prefill. */
  id: string;
  /** Its protocol. */
  protocol: string;
  /** Its title. */
  title: string;
  /** The protocol's purpose. */
  purpose?: string;
  /** The runtime that `Save` writes to; absent for a form that adds a runtime. */
  runtime?: RuntimeRef;
  /** Whether it can go to that runtime only, which found the device in its own network. */
  runtime_fixed?: boolean;
  /**
   * The runtimes a new connection can be saved to; each carries what choosing it does, which
   * reopens the form on it with the values typed so far (specification 25 §5.14).
   */
  runtime_choices: RuntimeChoice[];
  /** Why the chosen runtime cannot use it, and what helps. */
  warning?: string;
  /** Its sections: the first without a heading, then `Advanced`. */
  sections: FormSection[];
  /** Its buttons. */
  buttons: Action[];
  /** A note, such as that the endpoint is disabled. */
  note?: string;
}

/** A section of a form (panes.rs `FormSection`). */
export interface FormSection {
  /** Its heading; the first section has none. */
  heading?: string;
  /** Whether it stays closed until the user opens it or one of its fields is refused. */
  collapsed: boolean;
  /** Its fields. */
  fields: FormField[];
}

/** A field of a form (panes.rs `FormField`). */
export interface FormField {
  /** Its identity. */
  id: string;
  /** Its label. */
  label: string;
  /** Whether it is required. */
  required: boolean;
  /** The mark a required field carries after its label (Rust's text); absent for an optional field. */
  required_mark?: string;
  /** What it holds. */
  kind: FieldKind;
  /** Its value: the current one, the default or the prefill, chosen by Rust. */
  value: unknown;
  /** Its choices; for a text, what it offers beside anything else that the user types. */
  options: FieldOption[];
  /** Its help. */
  help: string;
  /** Why its value was refused. */
  error?: string;
  /** When it is shown. */
  visible_when?: VisibleWhen;
  /** Its list editor. */
  list?: ListEditor;
  /** The example shown while it is empty. */
  placeholder?: string;
  /** Whether Rust makes the form forget this value after a post: a route login's user name and password. */
  forget_after_post: boolean;
}

/** What a field holds (panes.rs `FieldKind`). */
export type FieldKind =
  | "text"
  | "number"
  | "boolean"
  | "choice"
  | "list"
  | "object"
  | "secret";

/** A choice of a field (panes.rs `FieldOption`). */
export interface FieldOption {
  /** Its value. */
  value: string;
  /** Its label. */
  label: string;
}

/** A field that is shown only while another field has a value (panes.rs `VisibleWhen`). */
export interface VisibleWhen {
  /** The other field. */
  field: string;
  /** The value. */
  equals: string;
}

/** The editor of a list field (panes.rs `ListEditor`). */
export interface ListEditor {
  /** The heading of an item, before its number, such as `Peer address` in `Peer address 1`. */
  item_title: string;
  /** The number of the first item: 0 where it is the item's place. */
  first_number: number;
  /** The button that adds one. */
  add_label: string;
  /** What shows without items. */
  empty_text: string;
  /** What shows while the connection has no such list at all, where that means something else. */
  absent_text?: string;
  /** Whether items can be added. */
  can_add: boolean;
  /** What an item holds. */
  item_kind: FieldKind;
  /** A new item. */
  item_template: unknown;
  /** The properties of the items that are objects, in their order. */
  properties: ListProperty[];
}

/** A property of the object items of a list (panes.rs `ListProperty`). */
export interface ListProperty {
  /** Its key in an item. */
  key: string;
  /** Its label. */
  label: string;
  /** What it does, in one sentence. */
  help: string;
  /** What it holds. */
  kind: FieldKind;
  /** Whether an item needs it. */
  required: boolean;
  /** An item has it only while its property `field` has one of these values. */
  visible_when?: { field: string; equals: string[] };
  /** Its choices. */
  options: FieldOption[];
  /** An example of what it takes, shown while it is empty. */
  placeholder?: string;
  /**
   * The properties that an item can set instead of this one, of which it sets exactly one, such as
   * `source_cidr` for `source_ip`.
   */
  alternatives: string[];
}

/** A runtime named in a dialog or a form (panes.rs `RuntimeRef`). */
export interface RuntimeRef {
  /** Its identity. */
  id: string;
  /** Its name. */
  name: string;
}

/**
 * A runtime a form can be reopened on, with what choosing it does (panes.rs `RuntimeChoice`,
 * specification 25 §5.14). Choosing it posts its `action`, which reopens the form on that runtime
 * with the values typed so far; the component decides nothing.
 */
export interface RuntimeChoice {
  /** Its identity. */
  id: string;
  /** Its name. */
  name: string;
  /** What choosing it does: `form.open` of the same form on that runtime. */
  action: Action;
}

/**
 * The result of an earlier action, shown in the pane that started it (mod.rs `Notice`,
 * specification 25 §5.13).
 */
export interface Notice {
  /** The pane that started the action, such as `form:<id>` or `inspector:<id>`. */
  pane: string;
  /** The result's tone. */
  tone: Tone;
  /** The result. */
  text: string;
  /** More about it. */
  detail?: string;
  /** What was tried, in its order. */
  steps?: Row[];
  /** The fields that were refused. */
  field_errors: FieldError[];
  /** What can be done next. */
  actions: Action[];
  /** The runtime whose next start takes the result over, after which it says nothing new. */
  until_start?: string;
}

/** A refused field of a form (mod.rs `FieldError`). */
export interface FieldError {
  /** The field. */
  field: string;
  /** Why. */
  message: string;
}

/** What a slow action reports while it runs (mod.rs `PendingAction`). */
export interface PendingAction {
  /** The operation's identity, such as `op-7`. */
  operation: string;
  /** The pane that started the action. */
  pane: string;
  /** The text of the action while it runs, such as `Starting…`. */
  text: string;
}

/** When the panel gathers again after an action (mod.rs `Refresh`). */
export type Refresh = "now" | "soon" | "none";

/**
 * The reply to one `trust-lsp.devicesAct` request: whether the action succeeded,
 * the result it shows and what VS Code runs. `effects` are the host's, so they stay opaque here.
 */
export interface ActReply {
  /** Whether the action succeeded. */
  ok: boolean;
  /** The result, shown in the pane that started the action (specification 25 §5.13). */
  notice?: Notice;
  /** What VS Code runs; the host runs each exactly as given. */
  effects: { kind: string }[];
  /** Whether the pane that started the action closes. */
  close_pane: boolean;
  /** When the panel gathers again. */
  refresh: Refresh;
  /** What a slow action reports now; its result arrives in `operations_done`. */
  pending?: PendingAction;
  /**
   * The form that `form.open` built for the payload, or the form of the connection that a form's Apply to running
   * runtime, Enable or Disable wrote, opened again on what the runtime stored (specification 25 §5.9); absent for
   * every other action.
   */
  form?: Form;
  /** The pane that follows, such as the choice of a server's variables after its address. */
  open?: PaneRequest;
}
