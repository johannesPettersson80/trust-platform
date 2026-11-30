// The add picker's groups (specification 25 §5.9). The catalog's groups and their entries are the
// server's (`add_groups` of `trust-lsp.devicesTopology`, grouped by
// `crates/trust-devices/src/panes/add.rs`, as the panel's add dialog is). The canvas puts the
// simulated plant's Simulation group before them (specification 47 §3): a plant is a product
// action, not a protocol of the catalog.

import type { CanvasAddGroup } from "../canvasCommands";

const SIMULATED_PLANT_PURPOSE = "Models a process behind normal PLC I/O.";

/** The `protocol` of the simulated plant's entry, which no protocol of the catalog uses. */
export const SIMULATED_PLANT_ENTRY = "simulated_plant";

export interface PlantPickerOption {
  eligible: boolean;
  disabledReason?: string;
}

export function plantPickerPresentation(option: PlantPickerOption): {
  disabled: boolean;
  purpose: string;
} {
  const reason = option.disabledReason?.trim();
  return {
    disabled: !option.eligible,
    purpose:
      !option.eligible && reason
        ? `${SIMULATED_PLANT_PURPOSE} ${reason}`
        : SIMULATED_PLANT_PURPOSE,
  };
}

/** The Simulation group, with the simulated plant's entry described by `purpose`. */
export function simulationGroup(purpose: string): CanvasAddGroup {
  return {
    label: "Simulation",
    advanced: false,
    entries: [
      { protocol: SIMULATED_PLANT_ENTRY, title: "Simulated plant", badge: "PLANT", purpose },
    ],
  };
}
