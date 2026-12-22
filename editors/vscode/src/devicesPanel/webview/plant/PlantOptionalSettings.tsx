import React from "react";

import type { PlantEditorView } from "./editorSession";

export type PlantOptionalDestination = "actuator" | "signals" | "realism" | "scenarios";

interface PlantOptionalSettingsProps {
  /** Rust's summary of each optional section. */
  summaries: PlantEditorView["summaries"];
  active?: PlantOptionalDestination;
  onActiveChange: (destination?: PlantOptionalDestination) => void;
}

const DESTINATIONS: ReadonlyArray<{
  id: PlantOptionalDestination;
  title: string;
  description: string;
}> = [
  {
    id: "actuator",
    title: "Actuator & command",
    description: "Limits and response between the PLC command and the plant.",
  },
  {
    id: "signals",
    title: "Signal conversions",
    description: "Scale, offset, initial command, and simulation step settings.",
  },
  {
    id: "realism",
    title: "Realism",
    description: "Optional process and sensor imperfections, applied in their displayed order.",
  },
  {
    id: "scenarios",
    title: "Scenarios",
    description: "Scheduled changes and faults in simulation time.",
  },
];

export function PlantOptionalSettings({ summaries, active, onActiveChange }: PlantOptionalSettingsProps) {
  return (
    <section className="plant-section" data-plant-optional-settings>
      <h3>Optional settings</h3>
      <p className="field-help">
        Open only the task you need. Configured settings stay summarized here when the editor is closed.
      </p>
      <div className="plant-tiles">
        {DESTINATIONS.map((destination) => {
          const open = active === destination.id;
          return (
            <article
              key={destination.id}
              data-plant-optional-destination={destination.id}
              className="plant-tile"
            >
              <div style={{ minWidth: 0 }}>
                <strong style={{ display: "block" }}>{destination.title}</strong>
                <span className="field-help" style={{ display: "block", marginTop: 2 }}>
                  {destination.description}
                </span>
                <span
                  data-plant-optional-summary={destination.id}
                  style={{ display: "block", marginTop: 5 }}
                >
                  {summaries[destination.id]}
                </span>
              </div>
              <button
                type="button"
                className="button small"
                data-plant-optional-open={destination.id}
                aria-expanded={open}
                onClick={() => onActiveChange(open ? undefined : destination.id)}
                style={{ alignSelf: "center", whiteSpace: "nowrap" }}
              >
                {open ? "Close" : "Edit"}
              </button>
            </article>
          );
        })}
      </div>
    </section>
  );
}
