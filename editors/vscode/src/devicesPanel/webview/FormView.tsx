// A form as Rust gives it (specification 25 §5.14): the fields in their order with their
// names, help and values, and the buttons. The panel keeps what the user types until it is sent.
// It evaluates one rule, for display only: a field's `visible_when`, which Rust evaluates again.

import React from "react";
import { ChevronRight, Info, LoaderCircle, TriangleAlert, X } from "lucide-react";

import { Actions } from "./ActionButton";
import { Field, Suggestions, ValueInput } from "./Field";
import type { Working } from "./engine";
import type { Form, FormField, Notice } from "./formTypes";
import { NoticeBox } from "./ItemPanel";
import { ListEditor } from "./ListEditor";
import { Badge, entryLook } from "./look";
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

/** Whether `field` is where the refusal of `path` is said: the field itself, or a property of an item of its
 * list, such as `points[0].address`. */
function says(field: FormField, path: string): boolean {
  if (path === field.id) {
    return true;
  }
  const [list, property] = path.split(/\[\d+\]\./);
  return (
    list === field.id && field.list?.properties.some((known) => known.key === property) === true
  );
}

/** The result of the form's last action as far as it still belongs to what the form says. */
function useRefusals(form: Form, notice: Notice | undefined, values: FormValues) {
  const [changed, setChanged] = React.useState<{ notice?: Notice; fields: string[] }>({
    fields: [],
  });
  const corrected = changed.notice === notice ? changed.fields : [];
  /** Why a field was refused, until the user changes it, or the part `at` of a list, such as `[0].address`. */
  const refusalOf = (field: FormField, at = ""): string | undefined =>
    corrected.includes(field.id)
      ? undefined
      : (notice?.field_errors.find((error) => error.field === field.id + at)?.message ??
        (at === "" ? field.error : undefined));
  const beside = fieldsOf(form).filter((field) => isVisible(field, values));
  const saidThere =
    notice !== undefined &&
    notice.field_errors.length > 0 &&
    notice.field_errors.every((error) => beside.some((field) => says(field, error.field)));
  return {
    refusalOf,
    isRefused: (field: FormField) =>
      refusalOf(field) !== undefined ||
      (!corrected.includes(field.id) &&
        notice?.field_errors.some((error) => error.field !== field.id && says(field, error.field)) ===
          true),
    /** What no field says itself. It answered values that are no longer there once one of them changed. */
    result: saidThere || corrected.length > 0 ? undefined : notice,
    corrects: (id: string) => setChanged({ notice, fields: [...corrected, id] }),
  };
}

/** The fields of a form, its result and its buttons. */
export function FormBody({
  form,
  notice,
  pending,
  drafts,
  onAction,
  onDismiss,
}: {
  form: Form;
  notice?: Notice;
  pending?: Working;
  drafts?: Drafts;
  onAction: (action: Action, values?: FormValues) => void;
  onDismiss: (notice: Notice) => void;
}) {
  const { values, change, sent } = useFormValues(form, drafts);
  const { refusalOf, isRefused, result, corrects } = useRefusals(form, notice, values);
  const choose = (action: Action) => {
    if (action.op.kind === "ui") {
      onAction(action);
      return;
    }
    onAction(action, values);
    sent();
  };
  const busy = pending === undefined ? undefined : (pending.action ?? "");
  /** A question about the values is answered first: its button leads on, and the form's would only ask again. */
  const asks = result?.actions.some((action) => action.emphasis === "primary") === true;
  const [main, ...others] = [...form.buttons].sort(
    (a, b) => Number(b.emphasis === "primary") - Number(a.emphasis === "primary"),
  );
  return (
    <form
      className="form"
      onSubmit={(event) => {
        event.preventDefault();
        if (main?.enabled === true && pending === undefined && !asks) {
          choose(main);
        }
      }}
    >
      {(form.runtime_choices.length > 1 || form.runtime_fixed === true) && (
        <RuntimeChooser form={form} onChoose={(action) => onAction(action, values)} />
      )}
      {form.warning !== undefined && (
        <section className="problem" data-tone="warning" role="status">
          <TriangleAlert size={17} aria-hidden="true" />
          <div>
            <p>{form.warning}</p>
          </div>
        </section>
      )}
      {form.sections.map((section, index) => {
        const fields = section.fields.filter((field) => isVisible(field, values));
        return fields.length === 0 ? null : (
          <FormPart
            key={section.heading ?? index}
            heading={section.heading}
            collapsed={section.collapsed}
            refused={fields.some(isRefused)}
          >
            {fields.map((field) => {
              const id = `${form.id}-${field.id}`;
              const refused = refusalOf(field);
              const onChange = (value: unknown) => {
                corrects(field.id);
                change(field.id, value);
              };
              return (
                <Field
                  key={field.id}
                  id={id}
                  label={field.label}
                  required={field.required_mark}
                  help={field.help}
                  switchLike={field.kind === "boolean"}
                  error={refused}
                >
                  {(described) =>
                    field.kind === "list" && field.list !== undefined ? (
                      <ListEditor
                        id={id}
                        editor={field.list}
                        value={values[field.id]}
                        refusalOf={(at) => refusalOf(field, at)}
                        onChange={onChange}
                      />
                    ) : (
                      <>
                        <ValueInput
                          id={id}
                          kind={field.kind}
                          value={values[field.id]}
                          options={field.options}
                          placeholder={field.placeholder}
                          described={described}
                          invalid={refused !== undefined}
                          onChange={onChange}
                        />
                        {field.kind === "text" && (
                          <Suggestions
                            options={field.options}
                            value={values[field.id]}
                            onChoose={onChange}
                          />
                        )}
                      </>
                    )
                  }
                </Field>
              );
            })}
          </FormPart>
        );
      })}
      <div className="form-foot">
        {pending !== undefined && pending.text !== "" && (
          <p className="working" role="status">
            {pending.text}
          </p>
        )}
        {result !== undefined && (
          <NoticeBox notice={result} onAction={choose} onDismiss={() => onDismiss(result)} />
        )}
        {form.note !== undefined && result === undefined && (
          <p className="info">
            <Info size={15} aria-hidden="true" />
            <span>{form.note}</span>
          </p>
        )}
        <div className="form-buttons">
          <Actions actions={others} className="row" busy={busy} onAction={choose} />
          <span className="spacer" />
          {main !== undefined && !asks && (
            <button
              type="submit"
              className={`button ${main.emphasis === "danger" ? "danger" : "primary"}`}
              disabled={!main.enabled || pending !== undefined}
              aria-busy={busy === main.id}
              title={main.reason}
            >
              {busy === main.id && <LoaderCircle size={15} strokeWidth={2} aria-hidden="true" />}
              {main.label}
            </button>
          )}
        </div>
        {main?.enabled === false && !asks && main.reason !== undefined && (
          <p className="reason">{main.reason}</p>
        )}
      </div>
    </form>
  );
}

/** The runtime whose program gets the connection, when there are several. */
function RuntimeChooser({
  form,
  onChoose,
}: {
  form: Form;
  onChoose: (action: Action) => void;
}) {
  const id = `${form.id}-runtime`;
  const { runtime, runtime_choices: choices } = form;
  return (
    <Field id={id} label="Runtime">
      {(described) => (
        <select
          id={id}
          className="input"
          aria-describedby={described}
          disabled={form.runtime_fixed}
          title={form.runtime_fixed === true ? "This runtime found it in its own network" : undefined}
          value={runtime?.id}
          onChange={(event) => {
            const chosen = choices.find((choice) => choice.id === event.target.value);
            if (chosen !== undefined) {
              onChoose(chosen.action);
            }
          }}
        >
          {runtime !== undefined && !choices.some((choice) => choice.id === runtime.id) && (
            <option value={runtime.id}>{runtime.name}</option>
          )}
          {choices.map((choice) => (
            <option key={choice.id} value={choice.id}>
              {choice.name}
            </option>
          ))}
        </select>
      )}
    </Field>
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
  onDismiss,
  onClose,
}: {
  form: Form;
  notice?: Notice;
  pending?: Working;
  drafts?: Drafts;
  onAction: (action: Action, values?: FormValues) => void;
  onDismiss: (notice: Notice) => void;
  onClose: () => void;
}) {
  return (
    <>
      <header className="side-head">
        <Badge look={entryLook(form.protocol)} size="l" />
        <div className="card-text">
          <h2>{form.title}</h2>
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
          onDismiss={onDismiss}
        />
      </div>
    </>
  );
}
