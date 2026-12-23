// What `trust-lsp.devicesSettings` answers (specification 25 §5.9): the settings of an item, as the
// files of its project hold them.

import type { Action } from "./types";

export type SettingKind =
  | "text"
  | "number"
  | "boolean"
  | "choice"
  | "secret"
  | "list"
  | "map"
  | "entry"
  | "group";

/** One setting, or one that holds others. */
export interface Setting {
  id: string;
  kind: SettingKind;
  label: string;
  /** Its key in the file. */
  key: string;
  /** What it does, in a sentence that is always there. */
  help?: string;
  /** More about it, for whoever asks. */
  details?: string;
  value?: string;
  /** What applies while the file does not say it. */
  default?: string;
  unit?: string;
  choices?: { value: string; label: string; help?: string }[];
  /** Whether the file has it. */
  present: boolean;
  removable: boolean;
  required: boolean;
  /** Whether it is under `More settings`. */
  advanced: boolean;
  summary?: string;
  /** What the button of a list says. */
  add?: string;
  /** What a table of names asks for. */
  names?: string;
  /** The setting of the same section whose value gives this one a meaning. */
  visible_when?: { id: string; equals: string[] };
  nodes?: Setting[];
}

export interface SettingsSection {
  id: string;
  group?: string;
  title: string;
  help?: string;
  summary?: string;
  document: string;
  nodes: Setting[];
}

export interface SettingsProblem {
  document: string;
  id?: string;
  text: string;
}

export interface SettingsAnswer {
  title: string;
  owner: "project" | "runtime" | "connection" | "chip";
  /** Who uses a saved change, and when. */
  effect: string;
  revision: string;
  sections: SettingsSection[];
  problems: SettingsProblem[];
  saved: boolean;
  /** The changes that were not made, because they would reach something else by now. */
  taken_back?: { documents: string[]; text: string };
  /** The item that these settings are of from now on, when the save gave it another name. */
  item?: string;
  next?: Action[];
  /** The button that takes the save back; a chip keeps no earlier settings. */
  undo?: Action;
  choose_registry?: boolean;
  /** The question before a save that stops a program. */
  asks?: { text: string; confirm: string; cancel: string };
  error?: { message: string };
}

/** One change of one setting, in the order in which the user made them. */
export interface SettingsChange {
  document: string;
  id: string;
  op: "set" | "add" | "remove";
  value?: string;
  /** A credential travels under this name, which the extension keeps out of every trace. */
  secret?: string;
}
