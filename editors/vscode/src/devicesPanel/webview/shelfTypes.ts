// What stands around this computer, and the options of the search for it (specification 25 §2 and
// §5.2). The names are Rust's (`crates/trust-devices/src/view/types/shelf.rs`); every value is
// drawn as given.

import type { Action, ItemSymbol, Row, Slot, Tone } from "./types";

/** The shelf under the canvas. */
export interface Shelf {
  open: boolean;
  title: string;
  /** What it holds, such as `3 new, 2 on the canvas already`. */
  summary?: string;
  /** How much of the search's time has passed, in percent, while one runs. */
  progress?: number;
  cards: FoundCard[];
  /** The heading of the finds that the canvas shows already. */
  known_heading: string;
  /** What to check after a search that found nothing. */
  empty_text?: string;
  /** Why the search could not run. */
  error_text?: string;
  /** `Cancel` or `Search again`, and `Options`. */
  actions: Action[];
  close?: Action;
  /** What takes one card off the shelf until the next search: `Not now`. */
  put_aside: string;
}

/** One thing that was found. */
export interface FoundCard {
  id: string;
  symbol: ItemSymbol;
  title: string;
  /** What it is, when its name does not say it. */
  what?: string;
  /** Its address or its port. */
  place?: string;
  /** How it is connected: `USB`, `Network`. */
  via: string;
  /** What the user should know before adding it. */
  note?: string;
  /** How it was found and what it said. */
  details: Row[];
  /** The item of the canvas that it is. */
  known?: { text: string; show: Action };
  /** What puts it on the canvas. */
  add?: Slot;
  /** Why it cannot be added. */
  reason?: string;
  /** The other things that can be done with it. */
  more: Action[];
}

/** The addresses that a search looks at besides, as they were typed. */
export interface TypedTargets {
  hosts: string;
  cidr: string;
}

/** The side panel with the options of the search. */
export interface SearchOptions {
  title: string;
  close_label: string;
  heading_targets: string;
  targets: {
    hosts_label: string;
    cidr_label: string;
    hosts_placeholder: string;
    cidr_placeholder: string;
  };
  heading_kinds: string;
  groups: { label: string; kinds: KindChoice[] }[];
  heading_from: string;
  from_help: string;
  from: OriginChoice[];
  /** `Search`, or `Cancel` while one runs. */
  search: Action;
  /** Opens the setting with the ports of TwinCAT controllers. */
  ports: Action;
  ports_text: string;
  show_ignored: { label: string; checked: boolean; action: Action };
  heading_results: string;
  results: { label: string; word: string; tone: Tone; reason?: string }[];
  update_text?: string;
  compare_with: Action;
  compare?: CompareView;
  error_text?: string;
}

/** A kind of thing to search for. */
export interface KindChoice {
  source: string;
  label: string;
  checked: boolean;
  enabled: boolean;
  /** Why it cannot be ticked, or what searching for it does. */
  note?: string;
  action?: Action;
}

/** A place to search from. */
export interface OriginChoice {
  label: string;
  enabled: boolean;
  reason?: string;
  selected: boolean;
  action: Action;
}

/** The comparison of the last search with the project. */
export interface CompareView {
  heading: string;
  missing: CompareList;
  unused: CompareList;
  differs: CompareList;
  not_compared: CompareList;
}

export interface CompareList {
  heading: string;
  rows: Row[];
  empty_text: string;
}
