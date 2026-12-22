// The issues of the project (specification 25 §5.14): what is wrong, where, and what helps.

import React from "react";
import { CircleCheck, X } from "lucide-react";

import { Actions } from "./ActionButton";
import { Dot } from "./look";
import type { Action, Issues } from "./types";

export function IssuesPanel({
  issues,
  onShow,
  onAction,
  onClose,
}: {
  issues: Issues;
  onShow: (item: string) => void;
  onAction: (action: Action) => void;
  onClose: () => void;
}) {
  return (
    <>
      <header className="side-head">
        <div className="card-text">
          <h2>Issues</h2>
          <span className="card-sub">{issues.button.text}</span>
        </div>
        <button type="button" className="quiet-icon" aria-label="Close" onClick={onClose}>
          <X size={16} aria-hidden="true" />
        </button>
      </header>
      <div className="side-body">
        {issues.groups.length === 0 && (
          <p className="empty">
            <CircleCheck size={18} aria-hidden="true" />
            Nothing needs your attention.
          </p>
        )}
        {issues.groups.map((group) => (
          <section key={group.item ?? group.item_name} className="issue-group">
            {group.item === undefined ? (
              <h3>{group.item_name}</h3>
            ) : (
              <button
                type="button"
                className="link"
                onClick={() => group.item !== undefined && onShow(group.item)}
              >
                {group.item_name}
              </button>
            )}
            {group.issues.map((issue) => (
              <article key={issue.id} className="issue">
                <span className="card-state" data-tone={issue.severity_tone}>
                  <Dot tone={issue.severity_tone} />
                  <strong>{issue.severity_word}</strong>
                </span>
                <p>{issue.text}</p>
                {issue.detail !== undefined && <p className="hint">{issue.detail}</p>}
                <Actions
                  className="row"
                  actions={[issue.recovery, issue.show].filter(
                    (action): action is Action => action !== undefined,
                  )}
                  onAction={onAction}
                />
              </article>
            ))}
          </section>
        ))}
      </div>
    </>
  );
}
