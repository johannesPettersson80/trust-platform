// A form as Rust gives it (specification 25 §5.4 and §5.9): the fields in their order with their
// names, help and values, and the buttons. The panel keeps what the user types until it is sent.
// It evaluates one rule, for display only: a field's `visible_when`, which Rust evaluates again.

import React from "react";
import { ChevronRight, Info, LoaderCircle, X } from "lucide-react";

import { Actions } from "./ActionButton";
import { Field, ValueInput } from "./Field";
import type { Working } from "./engine";
import type { Form, FormField, Notice } from "./formTypes";
import { ListEditor } from "./ListEditor";
import { Badge, protocolLook } from "./look";
import type { Action } from "./types";

export type FormValues = Record<string, unknown>;

/** What the user typed into a form, kept while the panel is open. A secret is never kept. */
export type Drafts = Map<string, FormValues>;

function fieldsOf(form: Form): FormField[] {
  return form.sections.flatMap((section) => section.fields);
}

/** The values a form starts from. A stored secret is never shown, so its field starts empty. */
function startOf(form: Form): FormValues {
  return Object.fromEntries(
    fieldsOf(form).map((field) => [field.id, field.kind === "secret" ? "" : field.value]),
  );
}

function isVisible(field: FormField, values: FormValues): boolean {
  const rule = field.visible_when;
  return rule === undefined || String(values[rule.field] ?? "") === rule.equals;
}

/** The fields of a form with what the user typed. */
export function useFormValues(form: Form, drafts?: Drafts) {
  const [values, setValues] = React.useState<FormValues>(() => ({
    ...startOf(form),
    ...drafts?.get(form.id),
  }));
  const change = (id: string, value: unknown) =>
    setValues((current) => {
      const next = { ...current, [id]: value };
      const kept = Object.fromEntries(
        fieldsOf(form)
          .filter((field) => field.kind !== "secret" && !field.forget_after_post)
          .map((field) => [field.id, next[field.id]]),
      );
      drafts?.set(form.id, kept);
      return next;
    });
  /** Empties the fields that are typed for one request only, such as a route's password. */
  const sent = () => {
    drafts?.delete(form.id);
    setValues((current) => {
      const next = { ...current };
      for (const field of fieldsOf(form)) {
        if (field.forget_after_post) {
          next[field.id] = "";
        }
      }
      return next;
    });
  };
  return { values, change, sent };
}

/** The fields of a form, its result and its buttons. */
export function FormBody({
  form,
  notice,
  pending,
  drafts,
  onAction,
}: {
  form: Form;
  notice?: Notice;
  pending?: Working;
  drafts?: Drafts;
  onAction: (action: Action, values?: FormValues) => void;
}) {
  const { values, change, sent } = useFormValues(form, drafts);
  // A refusal belongs to the values it refused: it goes when the user changes one of them.
  const [answered, setAnswered] = React.useState<Notice | undefined>(undefined);
  const current = notice === answered ? undefined : notice;
  const choose = (action: Action) => {
    if (action.op.kind === "ui") {
      onAction(action);
      return;
    }
    onAction(action, values);
    sent();
  };
  const busy = pending === undefined ? undefined : (pending.action ?? "");
  /** A question about the values is answered first: then its button leads on, and not the form's. */
  const asks = current?.actions.some((action) => action.emphasis === "primary") === true;
  const [main, ...others] = [...form.buttons].sort(
    (a, b) => Number(b.emphasis === "primary") - Number(a.emphasis === "primary"),
  );
  return (
    <form
      className="form"
      onSubmit={(event) => {
        event.preventDefault();
        if (main?.enabled === true && pending === undefined) {
          choose(main);
        }
      }}
    >
      {form.runtime_choices.length > 0 && (
        <Field id={`${form.id}-runs-on`} label="Runs on">
          {(described) => (
            <select
              id={`${form.id}-runs-on`}
              className="input"
              aria-describedby={described}
              value={form.runtime?.id}
              onChange={(event) => {
                const chosen = form.runtime_choices.find(
                  (choice) => choice.id === event.target.value,
                );
                if (chosen !== undefined) {
                  onAction(chosen.action, values);
                }
              }}
            >
              {form.runtime !== undefined &&
                !form.runtime_choices.some((choice) => choice.id === form.runtime?.id) && (
                  <option value={form.runtime.id}>{form.runtime.name}</option>
                )}
              {form.runtime_choices.map((choice) => (
                <option key={choice.id} value={choice.id}>
                  {choice.name}
                </option>
              ))}
            </select>
          )}
        </Field>
      )}
      {form.sections.map((section, index) => {
        const fields = section.fields.filter((field) => isVisible(field, values));
        const refusalOf = (field: FormField) =>
          current?.field_errors.find((entry) => entry.field === field.id)?.message ?? field.error;
        return fields.length === 0 ? null : (
          <FormPart
            key={section.heading ?? index}
            heading={section.heading}
            collapsed={section.collapsed}
            refused={fields.some((field) => refusalOf(field) !== undefined)}
          >
            {fields.map((field) => {
              const id = `${form.id}-${field.id}`;
              return (
                <Field
                  key={field.id}
                  id={id}
                  label={field.label}
                  help={field.help}
                  switchLike={field.kind === "boolean"}
                  error={refusalOf(field)}
                >
                  {(described) =>
                    field.kind === "list" && field.list !== undefined ? (
                      <ListEditor
                        id={id}
                        editor={field.list}
                        value={values[field.id]}
                        onChange={(value) => change(field.id, value)}
                      />
                    ) : (
                      <ValueInput
                        id={id}
                        kind={field.kind}
                        value={values[field.id]}
                        options={field.options}
                        placeholder={field.placeholder}
                        described={described}
                        onChange={(value) => {
                          setAnswered(notice);
                          change(field.id, value);
                        }}
                      />
                    )
                  }
                </Field>
              );
            })}
          </FormPart>
        );
      })}
      {form.note !== undefined && (
        <p className="info">
          <Info size={16} aria-hidden="true" />
          <span>{form.note}</span>
        </p>
      )}
      <div className="form-foot">
        {pending !== undefined && pending.text !== "" && (
          <p className="working" role="status">
            {pending.text}
          </p>
        )}
        {current !== undefined && (
          <div className="notice" data-tone={current.tone} role="status">
            <div>
              <strong>{current.text}</strong>
              {current.detail !== undefined && <p>{current.detail}</p>}
              <Actions actions={current.actions} className="row" onAction={choose} />
            </div>
          </div>
        )}
        <div className="form-buttons">
          {others.map((action) => (
            <Actions
              key={action.id}
              actions={[action]}
              className="row"
              busy={busy}
              onAction={choose}
            />
          ))}
          <span className="spacer" />
          {main !== undefined && (
            <button
              type="submit"
              className={`button ${main.emphasis === "danger" ? "danger" : asks ? "" : "primary"}`}
              disabled={!main.enabled || pending !== undefined}
              aria-busy={busy === main.id}
              title={main.reason}
            >
              {busy === main.id && <LoaderCircle size={15} strokeWidth={2} aria-hidden="true" />}
              {main.label}
            </button>
          )}
        </div>
      </div>
    </form>
  );
}

/** The fields of one section. What works for nearly everybody as it is stays closed until the user
 * opens it, or until something in it has to be corrected. */
function FormPart({
  heading,
  collapsed,
  refused,
  children,
}: {
  heading?: string;
  collapsed: boolean;
  refused: boolean;
  children: React.ReactNode;
}) {
  const [open, setOpen] = React.useState(false);
  if (!collapsed) {
    return (
      <section className="form-section">
        {heading !== undefined && <h3>{heading}</h3>}
        {children}
      </section>
    );
  }
  const shown = open || refused;
  return (
    <section className="form-section">
      <button
        type="button"
        className="fold"
        aria-expanded={shown}
        onClick={() => setOpen(!shown)}
      >
        <ChevronRight size={15} aria-hidden="true" />
        {heading}
      </button>
      {shown && children}
    </section>
  );
}

/** A form in the panel at the right. */
export function FormView({
  form,
  notice,
  pending,
  drafts,
  onAction,
  onClose,
}: {
  form: Form;
  notice?: Notice;
  pending?: Working;
  drafts?: Drafts;
  onAction: (action: Action, values?: FormValues) => void;
  onClose: () => void;
}) {
  return (
    <>
      <header className="side-head">
        <Badge look={protocolLook(form.protocol)} size="l" />
        <div className="card-text">
          <h2 title={form.title}>{form.title}</h2>
          <span className="card-sub">{form.owner_line}</span>
        </div>
        <button type="button" className="quiet-icon" aria-label="Close" onClick={onClose}>
          <X size={16} aria-hidden="true" />
        </button>
      </header>
      <div className="side-body">
        {form.purpose !== undefined && <p className="purpose">{form.purpose}</p>}
        <FormBody
          form={form}
          notice={notice}
          pending={pending}
          drafts={drafts}
          onAction={onAction}
        />
      </div>
    </>
  );
}
