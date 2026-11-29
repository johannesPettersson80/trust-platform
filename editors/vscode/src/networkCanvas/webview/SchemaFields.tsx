import React from "react";
import type {
  CommFieldSchema,
  CommListItemField,
  CommProtocolSchema,
} from "../../communication/schemaForm";

// Shared schema-driven form bits used by the editable inspector (and the add flow): a protocol
// schema and a params object as the editable text values the form shows. The form posts those
// values as typed; the server converts them by the fields' types (specification 25 §5.9).

export function defaultsFor(protocol: CommProtocolSchema): Record<string, string> {
  const values: Record<string, string> = {};
  for (const field of protocol.fields) {
    values[field.id] = stringifyDefault(field.default);
  }
  return values;
}

// Pre-fill from a node's CURRENT config params (edit), falling back to schema defaults (add).
export function valuesFor(
  protocol: CommProtocolSchema,
  params?: Record<string, unknown>
): Record<string, string> {
  const values = defaultsFor(protocol);
  if (params) {
    for (const field of protocol.fields) {
      if (field.id in params) {
        values[field.id] = stringifyDefault(params[field.id]);
      }
    }
  }
  return values;
}

function stringifyDefault(value: unknown): string {
  if (value === undefined || value === null) {
    return "";
  }
  if (typeof value === "object") {
    return JSON.stringify(value, null, 0);
  }
  return String(value);
}

type JsonObject = Record<string, unknown>;

function parseArray(raw: string): { ok: true; value: unknown[] } | { ok: false; value: unknown[] } {
  try {
    const parsed = JSON.parse(raw || "[]");
    return Array.isArray(parsed) ? { ok: true, value: parsed } : { ok: false, value: [] };
  } catch {
    return { ok: false, value: [] };
  }
}

function cloneValue(value: unknown): unknown {
  if (Array.isArray(value) || isPlainObject(value)) {
    return JSON.parse(JSON.stringify(value)) as unknown;
  }
  return value;
}

function isPlainObject(value: unknown): value is JsonObject {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

function labelForKey(key: string): string {
  return key
    .replace(/_/g, " ")
    .replace(/\b\w/g, (char) => char.toUpperCase());
}

function valueKind(value: unknown): "number" | "boolean" | "text" {
  if (typeof value === "number") {
    return "number";
  }
  if (typeof value === "boolean") {
    return "boolean";
  }
  return "text";
}

function stringValue(value: unknown): string {
  if (value === undefined || value === null) {
    return "";
  }
  return String(value);
}

function parseEditedValue(raw: string, previous: unknown): unknown {
  switch (valueKind(previous)) {
    case "number": {
      const parsed = Number(raw);
      return Number.isFinite(parsed) ? parsed : raw;
    }
    case "boolean":
      return raw === "true";
    case "text":
    default:
      return raw;
  }
}

// The described properties in their order (each property of a one-of group, beside the one the item
// starts with; specification 25 §5.9), then the template's and the item's own.
function objectKeys(item: JsonObject, template: JsonObject, itemFields: CommListItemField[]): string[] {
  return Array.from(
    new Set([...itemFields.map((property) => property.id), ...Object.keys(template), ...Object.keys(item)])
  );
}

function BooleanControl({
  checked,
  label,
  onChange,
}: {
  checked: boolean;
  label: string;
  onChange: (checked: boolean) => void;
}) {
  return (
    <span className="trust-checkbox">
      <input
        type="checkbox"
        aria-label={label}
        checked={checked}
        onChange={(e) => onChange(e.target.checked)}
      />
      <span>{checked ? "On" : "Off"}</span>
    </span>
  );
}

function JsonArrayField({
  field,
  value,
  inputClass,
  onChange,
}: {
  field: CommFieldSchema;
  value: string;
  inputClass: string;
  onChange: (v: string) => void;
}) {
  const parsed = parseArray(value);
  const items = parsed.value;
  // The catalog's words and seed of the list (specification 11): adding appends its item template,
  // and a list whose items come only from Discover or Browse has none, so it offers no Add.
  const list = field.list;
  const noun = list?.item_noun ?? field.label;
  const template = list?.item_template;
  const canAdd = template !== undefined && template !== null;
  const updateItems = (next: unknown[]) => onChange(JSON.stringify(next));
  const addItem = () => {
    if (!canAdd) {
      return;
    }
    updateItems([...items, cloneValue(template)]);
  };
  const removeItem = (index: number) => {
    updateItems(items.filter((_, itemIndex) => itemIndex !== index));
  };
  const updateItem = (index: number, next: unknown) => {
    updateItems(items.map((item, itemIndex) => (itemIndex === index ? next : item)));
  };

  if (!parsed.ok) {
    return (
      <div className="trust-array">
        <textarea
          value={value}
          onChange={(e) => onChange(e.target.value)}
          rows={3}
          className={inputClass}
          style={{ resize: "vertical", fontFamily: "var(--trust-mono)" }}
        />
        <div className="trust-field__message trust-field__message--error">
          Existing value is not a valid list yet. Fix it here or reset the field.
        </div>
      </div>
    );
  }

  return (
    <div className="trust-array" data-field-type="json_array">
      {items.length === 0 ? (
        <div className="trust-array__empty">{list?.empty_text}</div>
      ) : (
        items.map((item, index) => (
          <JsonArrayItem
            key={index}
            index={index}
            itemLabel={noun}
            item={item}
            template={template}
            itemFields={list?.item_fields ?? []}
            onRemove={() => removeItem(index)}
            onChange={(next) => updateItem(index, next)}
          />
        ))
      )}
      {canAdd && (
        <button type="button" className="trust-button trust-array__add" onClick={addItem}>
          Add {noun}
        </button>
      )}
    </div>
  );
}

function JsonArrayItem({
  index,
  itemLabel,
  item,
  template,
  itemFields,
  onRemove,
  onChange,
}: {
  index: number;
  itemLabel: string;
  item: unknown;
  template: unknown;
  itemFields: CommListItemField[];
  onRemove: () => void;
  onChange: (next: unknown) => void;
}) {
  if (isPlainObject(item)) {
    const objectTemplate = isPlainObject(template) ? template : {};
    const keys = objectKeys(item, objectTemplate, itemFields);
    const propertyLabel = (key: string) =>
      itemFields.find((property) => property.id === key)?.label ?? labelForKey(key);
    return (
      <div className="trust-array__item">
        <div className="trust-array__item-header">
          <span>{itemLabel.charAt(0).toUpperCase() + itemLabel.slice(1)} {index + 1}</span>
          <button type="button" className="trust-button trust-array__remove" onClick={onRemove}>
            Remove
          </button>
        </div>
        <div className="trust-array__grid">
          {keys.map((key) => {
            const current = item[key] ?? objectTemplate[key] ?? "";
            const kind = valueKind(current);
            return (
              <label key={key} className="trust-array__property">
                <span>{propertyLabel(key)}</span>
                {kind === "boolean" ? (
                  <BooleanControl
                    checked={Boolean(current)}
                    label={propertyLabel(key)}
                    onChange={(checked) => onChange({ ...item, [key]: checked })}
                  />
                ) : (
                  <input
                    className="trust-input"
                    type={kind === "number" ? "number" : "text"}
                    value={stringValue(current)}
                    onChange={(e) => onChange({ ...item, [key]: parseEditedValue(e.target.value, current) })}
                  />
                )}
              </label>
            );
          })}
        </div>
      </div>
    );
  }

  const kind = valueKind(item);
  return (
    <div className="trust-array__item">
      <div className="trust-array__item-header">
        <span>{itemLabel.charAt(0).toUpperCase() + itemLabel.slice(1)} {index + 1}</span>
        <button type="button" className="trust-button trust-array__remove" onClick={onRemove}>
          Remove
        </button>
      </div>
      {kind === "boolean" ? (
        <BooleanControl
          checked={Boolean(item)}
          label={itemLabel}
          onChange={(checked) => onChange(checked)}
        />
      ) : (
        <input
          className="trust-input"
          type={kind === "number" ? "number" : "text"}
          value={stringValue(item)}
          onChange={(e) => onChange(parseEditedValue(e.target.value, item))}
        />
      )}
    </div>
  );
}

export function Field({
  field,
  value,
  error,
  onChange,
}: {
  field: CommFieldSchema;
  value: string;
  error?: string;
  onChange: (v: string) => void;
}) {
  const inputClass = error ? "trust-input trust-input--error" : "trust-input";
  const isBooleanField = field.type === "bool" || field.type === "boolean";
  return (
    <div className="trust-field">
      <label>
        {field.label}
        {field.required && <span className="trust-field__required"> *</span>}
      </label>
      {isBooleanField ? (
        <BooleanControl
          checked={value === "true"}
          label={field.label}
          onChange={(checked) => onChange(String(checked))}
        />
      ) : field.options && field.options.length > 0 ? (
        <select value={value} onChange={(e) => onChange(e.target.value)} className={inputClass}>
          {field.options.map((o) => (
            <option key={o} value={o}>
              {field.option_labels?.[o] ?? o}
            </option>
          ))}
        </select>
      ) : field.type === "json_array" ? (
        <JsonArrayField field={field} value={value} inputClass={inputClass} onChange={onChange} />
      ) : field.type === "json_object" ? (
        <textarea
          value={value}
          onChange={(e) => onChange(e.target.value)}
          rows={3}
          className={inputClass}
          style={{ resize: "vertical", fontFamily: "var(--trust-mono)" }}
        />
      ) : (
        <input
          type={field.secret ? "password" : field.type === "number" ? "number" : "text"}
          value={value}
          onChange={(e) => onChange(e.target.value)}
          className={inputClass}
        />
      )}
      {error ? (
        <div className="trust-field__message trust-field__message--error">{error}</div>
      ) : field.help ? (
        <div className="trust-field__message">{field.help}</div>
      ) : null}
    </div>
  );
}
