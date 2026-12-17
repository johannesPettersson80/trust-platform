// Pure model for the host "Set up runtime…" wizard (§0.6.0). NO React/vscode, so it's unit-testable.
// The wizard offers ONLY what the backend can actually do; unbuilt options are surfaced under an explicit
// "coming soon" area (NOT sprayed as live buttons) — §0.6.12 omit-vs-grey rule.

export type SetUpRuntimeOptionId = "connect" | "local" | "install" | "docker";

export interface SetUpRuntimeOption {
  readonly id: SetUpRuntimeOptionId;
  readonly label: string;
  readonly detail: string;
  readonly available: boolean;
  readonly reason?: string; // why it's unavailable (shown when !available)
}

export interface SetUpRuntimeCaps {
  readonly connectExisting: boolean; // add a control endpoint — exists today
  readonly runLocal: boolean; // scaffold a runtime project on this host — exists today
  readonly installNative: boolean; // remote install over SSH — exists today (specification 25 §5.2)
  readonly docker: boolean; // run as a container — phase 12
}

// v1 capabilities: connect, add-local and the install over SSH exist; Docker is v2 (phase 12).
export const V1_SETUP_CAPS: SetUpRuntimeCaps = {
  connectExisting: true,
  runLocal: true,
  installNative: true,
  docker: false,
};

const LATER = "Available in a later release.";

export function setUpRuntimeOptions(
  caps: SetUpRuntimeCaps
): SetUpRuntimeOption[] {
  return [
    {
      id: "connect",
      label: "Connect existing runtime",
      detail: "Use a runtime already running on another computer or controller.",
      available: caps.connectExisting,
      reason: caps.connectExisting ? undefined : LATER,
    },
    {
      id: "local",
      label: "Run a runtime on this computer",
      detail: "Create a managed runtime project here, then select it as the Target and click Start.",
      available: caps.runLocal,
      reason: caps.runLocal ? undefined : LATER,
    },
    {
      id: "install",
      label: "Install truST runtime",
      detail: "Install on another computer over SSH.",
      available: caps.installNative,
      reason: caps.installNative ? undefined : LATER,
    },
    {
      id: "docker",
      label: "Run in Docker",
      detail: "Run the runtime as a container.",
      available: caps.docker,
      reason: caps.docker ? undefined : LATER,
    },
  ];
}
