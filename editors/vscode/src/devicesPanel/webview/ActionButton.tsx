// One action as Rust gives it (specification 25 §5.14): its label, whether it is allowed and why
// not, and its question before something that cannot be undone. A refused action stays in the tab
// order and a click on it says why, because a tooltip alone reaches neither keyboard nor touch.

import React from "react";
import {
  Activity,
  Bug,
  Crosshair,
  Download,
  FileText,
  FolderSearch,
  GitCompareArrows,
  KeyRound,
  ListChecks,
  LoaderCircle,
  type LucideIcon,
  Maximize,
  Pencil,
  Play,
  Plug,
  Plus,
  Power,
  PowerOff,
  Radar,
  Radio,
  RefreshCw,
  ScrollText,
  SlidersHorizontal,
  Square,
  Stethoscope,
  Trash2,
  Unplug,
  Upload,
  Zap,
} from "lucide-react";

import type { Action } from "./types";

const ICONS: Record<string, LucideIcon> = {
  start: Play,
  program_start: Play,
  program_resume: Play,
  stop: Square,
  program_stop: Square,
  restart: RefreshCw,
  try_again: RefreshCw,
  transfer: Upload,
  live_values: Activity,
  debug: Bug,
  connect: Plug,
  disconnect: Unplug,
  enter_address: Pencil,
  edit: Pencil,
  install: Download,
  update: Download,
  connect_runtime: Plug,
  add_runtime: Plus,
  focus: Maximize,
  choose_variables: ListChecks,
  set_auth_token: KeyRound,
  set_run_target: Crosshair,
  identify: Radio,
  logs: ScrollText,
  open_file: FileText,
  settings: SlidersHorizontal,
  chip_settings: SlidersHorizontal,
  test: Zap,
  diagnose: Stethoscope,
  browse: FolderSearch,
  enable: Power,
  disable: PowerOff,
  remove: Trash2,
  search: Radar,
  again: RefreshCw,
  options: SlidersHorizontal,
  compare: GitCompareArrows,
};

/** The icon of an action, when it has one. */
export function actionIcon(id: string): LucideIcon | undefined {
  return ICONS[id];
}

/** The class that draws an action's emphasis. */
export function emphasisClass(action: Action): string {
  switch (action.emphasis) {
    case "primary":
      return "primary";
    case "danger":
      return "danger";
    default:
      return "";
  }
}

export function ActionButton({
  action,
  busy,
  className = "",
  icon = true,
  onAction,
  onRefused,
}: {
  action: Action;
  /** The id of the action that runs now; nothing else can be chosen until it ends. */
  busy?: string;
  className?: string;
  icon?: boolean;
  onAction: (action: Action) => void;
  /** Called with the action when it is not allowed, to say why. */
  onRefused?: (action: Action) => void;
}) {
  const [asking, setAsking] = React.useState(false);
  const { confirm } = action;
  const runs = busy === action.id;
  const Icon = runs ? LoaderCircle : icon ? ICONS[action.id] : undefined;
  const off = !action.enabled || busy !== undefined;
  if (asking && confirm !== undefined) {
    return (
      <div className="question" role="group" aria-label={action.label}>
        <p>{confirm.text}</p>
        <div className="row">
          <button
            type="button"
            className={`button ${action.emphasis === "danger" ? "danger" : "primary"}`}
            autoFocus
            onClick={() => {
              setAsking(false);
              onAction(action);
            }}
          >
            {confirm.confirm}
          </button>
          <button type="button" className="button" onClick={() => setAsking(false)}>
            {confirm.cancel}
          </button>
        </div>
      </div>
    );
  }
  return (
    <button
      type="button"
      className={`button ${emphasisClass(action)} ${className}`}
      data-action={action.id}
      aria-disabled={off}
      aria-busy={runs}
      title={action.reason}
      onClick={() => {
        if (busy !== undefined) {
          return;
        }
        if (!action.enabled) {
          onRefused?.(action);
        } else if (confirm !== undefined) {
          setAsking(true);
        } else {
          onAction(action);
        }
      }}
    >
      {Icon !== undefined && <Icon size={15} strokeWidth={2} aria-hidden="true" />}
      {action.label}
    </button>
  );
}

/** Several actions, with the reason of the refused one that the user chose. */
export function Actions({
  actions,
  className = "actions",
  busy,
  onAction,
}: {
  actions: Action[];
  className?: string;
  busy?: string;
  onAction: (action: Action) => void;
}) {
  const [refused, setRefused] = React.useState<string | undefined>(undefined);
  const reason = actions.find((action) => action.id === refused && !action.enabled)?.reason;
  if (actions.length === 0) {
    return null;
  }
  return (
    <>
      <div className={className}>
        {actions.map((action) => (
          <ActionButton
            key={action.id}
            action={action}
            busy={busy}
            onAction={onAction}
            onRefused={(chosen) => setRefused(chosen.id)}
          />
        ))}
      </div>
      {reason !== undefined && (
        <p className="reason" role="status">
          {reason}
        </p>
      )}
    </>
  );
}
