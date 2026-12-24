// The options of the search for devices (specification 25 §2): an address that is known, what to look
// for and from where, how each kind ended, and the comparison with the project. Nobody needs them
// for a first search. Rust gives every text and rule.

import React from "react";
import { X } from "lucide-react";

import { ActionButton, Actions } from "./ActionButton";
import { Field, ValueInput } from "./Field";
import type { Notice } from "./formTypes";
import { NoticeBox } from "./ItemPanel";
import { Dot } from "./look";
import type { CompareList, KindChoice, SearchOptions as Options, TypedTargets } from "./shelfTypes";
import type { Action } from "./types";

export function SearchOptions({
  options,
  typed,
  notice,
  onTyped,
  onAction,
  onDismiss,
  onClose,
}: {
  options: Options;
  /** The addresses that the user typed. */
  typed: TypedTargets;
  notice?: Notice;
  onTyped: (typed: TypedTargets) => void;
  onAction: (action: Action, values?: Record<string, unknown>) => void;
  onDismiss: (notice: Notice) => void;
  onClose: () => void;
}) {
  const { compare, search, targets } = options;
  const errorOf = (field: string) =>
    notice?.field_errors.find((error) => error.field === field)?.message;
  const address = (field: keyof TypedTargets, label: string, example: string) => (
    <Field id={`search-${field}`} label={label} error={errorOf(field)}>
      {(described) => (
        <ValueInput
          id={`search-${field}`}
          kind="text"
          value={typed[field]}
          options={[]}
          placeholder={example}
          described={described}
          invalid={errorOf(field) !== undefined}
          onChange={(value) => onTyped({ ...typed, [field]: String(value) })}
        />
      )}
    </Field>
  );
  return (
    <>
      <header className="side-head">
        <div className="card-text">
          <h2>{options.title}</h2>
        </div>
        <button
          type="button"
          className="quiet-icon"
          aria-label={options.close_label}
          title={options.close_label}
          onClick={onClose}
        >
          <X size={16} aria-hidden="true" />
        </button>
      </header>
      <div className="side-body search-options">
        {options.error_text !== undefined && <p className="field-error">{options.error_text}</p>}
        {notice !== undefined && notice.field_errors.length === 0 && (
          <NoticeBox notice={notice} onAction={onAction} onDismiss={() => onDismiss(notice)} />
        )}
        <form
          className="search-targets"
          onSubmit={(event) => {
            event.preventDefault();
            if (search.enabled && search.confirm === undefined) {
              onAction(search, { targets: typed });
            }
          }}
        >
          <h3>{options.heading_targets}</h3>
          {address("hosts", targets.hosts_label, targets.hosts_placeholder)}
          {address("cidr", targets.cidr_label, targets.cidr_placeholder)}
          {/* Return in an address searches. */}
          <button type="submit" hidden />
        </form>
        <section>
          <h3>{options.heading_from}</h3>
          <p className="field-help">{options.from_help}</p>
          <div role="radiogroup" aria-label={options.heading_from} className="ticks">
            {options.from.map((from) => (
              <label key={from.label} className="tick" data-off={!from.enabled}>
                <input
                  type="radio"
                  name="search-from"
                  checked={from.selected}
                  disabled={!from.enabled}
                  onChange={() => onAction(from.action)}
                />
                <span>
                  {from.label}
                  {from.reason !== undefined && <small>{from.reason}</small>}
                </span>
              </label>
            ))}
          </div>
        </section>
        <section>
          <h3>{options.heading_kinds}</h3>
          {options.groups.map((group) => (
            <fieldset key={group.label} className="ticks">
              <legend>{group.label}</legend>
              {group.kinds.map((kind) => (
                <Kind key={kind.source} kind={kind} onAction={onAction} />
              ))}
            </fieldset>
          ))}
          <label className="tick">
            <input
              type="checkbox"
              checked={options.show_ignored.checked}
              onChange={() => onAction(options.show_ignored.action)}
            />
            <span>{options.show_ignored.label}</span>
          </label>
        </section>
        {options.update_text !== undefined && <p className="field-help">{options.update_text}</p>}
        {options.results.length > 0 && (
          <section>
            <h3>{options.heading_results}</h3>
            <dl className="results">
              {options.results.map((row) => (
                <div key={row.label}>
                  <dt>{row.label}</dt>
                  <dd className="card-state" data-tone={row.tone}>
                    <Dot tone={row.tone} />
                    <span>{row.word}</span>
                  </dd>
                  {row.reason !== undefined && <dd className="field-help">{row.reason}</dd>}
                </div>
              ))}
            </dl>
          </section>
        )}
        {compare !== undefined && (
          <section>
            <h3>{compare.heading}</h3>
            {[compare.missing, compare.differs, compare.unused, compare.not_compared].map((list) => (
              <Compared key={list.heading} list={list} />
            ))}
          </section>
        )}
        <div className="row">
          <ActionButton action={options.compare_with} onAction={onAction} />
        </div>
        <div className="beside">
          <p className="field-help">{options.ports_text}</p>
          <ActionButton action={options.ports} className="small" onAction={onAction} />
        </div>
        <footer className="save-bar">
          <Actions
            actions={[search]}
            className="form-buttons"
            onAction={(action) => onAction(action, { targets: typed })}
          />
        </footer>
      </div>
    </>
  );
}

function Kind({ kind, onAction }: { kind: KindChoice; onAction: (action: Action) => void }) {
  const { action } = kind;
  return (
    <label className="tick" data-off={!kind.enabled}>
      <input
        type="checkbox"
        checked={kind.checked}
        disabled={!kind.enabled || action === undefined}
        onChange={() => action !== undefined && onAction(action)}
      />
      <span>
        {kind.label}
        {kind.note !== undefined && <small>{kind.note}</small>}
      </span>
    </label>
  );
}

function Compared({ list }: { list: CompareList }) {
  return (
    <div className="compared">
      <h4>{list.heading}</h4>
      {list.rows.length === 0 ? (
        <p className="field-help">{list.empty_text}</p>
      ) : (
        <ul>
          {list.rows.map((row) => (
            <li key={`${row.label} ${row.value}`}>
              <strong>{row.label}</strong>
              <span>{row.value}</span>
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}
