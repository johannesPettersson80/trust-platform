// The first steps (specification 25 §5.4), while no project is open and no runtime is known. Rust
// says what they are; each is one button.

import React from "react";

import { Badge, symbolLook } from "./look";
import type { Action, EmptyPlant } from "./types";

export function Welcome({
  empty,
  onAction,
}: {
  empty: EmptyPlant;
  onAction: (action: Action) => void;
}) {
  return (
    <section className="welcome" aria-labelledby="welcome-title">
      <h2 id="welcome-title">{empty.title}</h2>
      <p>{empty.text}</p>
      <div className="welcome-choices">
        {empty.choices.map((choice) => (
          <button
            key={choice.action.id}
            type="button"
            className="welcome-choice"
            disabled={!choice.action.enabled}
            title={choice.action.reason}
            onClick={() => onAction(choice.action)}
          >
            <Badge look={symbolLook(choice.symbol)} size="l" />
            <strong>{choice.title}</strong>
            <span>{choice.text}</span>
          </button>
        ))}
      </div>
    </section>
  );
}
