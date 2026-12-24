// The Add dialog contract of the new panel. The names and the enum spellings are Rust's
// (`crates/trust-devices/src/view/types/panes.rs`); every value is drawn as given and never
// recomputed in TypeScript. An absent `Option` is omitted, so those fields are optional.

import type { Action } from "./types";

/** The add dialog, which every golden view carries as `add` (panes.rs `AddDialog`, specification 25 §5.14). */
export interface AddDialog {
  /** Its title. */
  title: string;
  /** The heading of what the shelf holds (Rust's text). */
  found_heading: string;
  /** The `Runtimes` group, first. */
  runtimes: AddGroup;
  /** The other groups, in their canonical order. */
  groups: AddGroup[];
  /** Why the catalog is missing; drawn as the dialog's notice in place of the groups. */
  catalog_state?: string;
  /** The accessible name of the close button (Rust's text). */
  close_label: string;
}

/** A group of the add dialog (panes.rs `AddGroup`). */
export interface AddGroup {
  /** Its name. */
  label: string;
  /** Its entries. */
  entries: AddEntry[];
}

/** An entry of the add dialog (panes.rs `AddEntry`). */
export interface AddEntry {
  /** Its protocol. */
  protocol: string;
  /** Its title. */
  title: string;
  /** Its badge. */
  badge: string;
  /** Its purpose. */
  purpose: string;
  /** What choosing it does. */
  action: Action;
}
