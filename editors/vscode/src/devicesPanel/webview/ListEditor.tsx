// The items of a list setting, such as the points of a Modbus device (specification 25 §5.9).
// Rust gives the item's form, its words and the item that `Add` appends; the editor sends the
// whole list back.

import React from "react";
import { Plus, X } from "lucide-react";

import { ValueInput } from "./Field";
import type { ListEditor as ListForm, ListProperty } from "./formTypes";

function isObject(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

/** Whether an item shows `property`: what it holds, and what a new item would ask for. */
function shows(property: ListProperty, item: Record<string, unknown>, fresh: unknown): boolean {
  const set = (key: string) => key in item;
  const rule = property.visible_when;
  if (rule !== undefined && !rule.equals.includes(String(item[rule.field] ?? ""))) {
    return false;
  }
  return (
    set(property.key) ||
    (isObject(fresh) && property.key in fresh && !property.alternatives.some(set))
  );
}

export function ListEditor({
  id,
  editor,
  value,
  disabled = false,
  refusalOf = () => undefined,
  onChange,
}: {
  id: string;
  editor: ListForm;
  value: unknown;
  disabled?: boolean;
  /** Why a property of an item was refused, such as that of `[0].address`. */
  refusalOf?: (key: string) => string | undefined;
  onChange: (value: unknown) => void;
}) {
  const items: unknown[] = Array.isArray(value) ? value : [];
  const without = (value === null ? editor.absent_text : undefined) ?? editor.empty_text;
  const replace = (index: number, item: unknown) =>
    onChange(items.map((current, at) => (at === index ? item : current)));
  return (
    <div className="items" id={id} role="group">
      {items.length === 0 && <p className="field-help">{without}</p>}
      {items.map((item, index) => {
        const title = `${editor.item_title} ${index + editor.first_number}`;
        const remove = (
          <button
            type="button"
            className="quiet-icon item-remove"
            aria-label={`Remove ${title}`}
            title="Remove"
            disabled={disabled}
            onClick={() => onChange(items.filter((_, at) => at !== index))}
          >
            <X size={14} aria-hidden="true" />
          </button>
        );
        // One value is a line of its own; several that belong together have a frame.
        return isObject(item) ? (
          <fieldset key={index} className="item">
            <legend>{title}</legend>
            {remove}
            <div className="item-grid">
              {editor.properties
                .filter((property) => shows(property, item, editor.item_template))
                .map((property) => (
                  <Property
                    key={property.key}
                    id={`${id}-${index}-${property.key}`}
                    property={property}
                    item={item}
                    all={editor.properties}
                    helped={index === 0}
                    refused={refusalOf(`[${index}].${property.key}`)}
                    disabled={disabled}
                    onChange={(next) => replace(index, next)}
                  />
                ))}
            </div>
          </fieldset>
        ) : (
          <div key={index} className="item-line">
            <ValueInput
              id={`${id}-${index}`}
              kind={editor.item_kind}
              name={title}
              value={item}
              options={[]}
              disabled={disabled}
              onChange={(next) => replace(index, next)}
            />
            {remove}
          </div>
        );
      })}
      <button
        type="button"
        className="button small"
        disabled={disabled || !editor.can_add}
        onClick={() => onChange([...items, structuredClone(editor.item_template)])}
      >
        <Plus size={14} aria-hidden="true" />
        {editor.add_label}
      </button>
    </div>
  );
}

/** One property of an item. An item sets one of several alternatives, such as a tag or a slice. */
function Property({
  id,
  property,
  item,
  all,
  helped,
  refused,
  disabled,
  onChange,
}: {
  id: string;
  property: ListProperty;
  item: Record<string, unknown>;
  all: ListProperty[];
  /** The first item says what each property is; the others are the same. */
  helped: boolean;
  refused?: string;
  disabled: boolean;
  onChange: (item: Record<string, unknown>) => void;
}) {
  const choices = [property.key, ...property.alternatives]
    .map((key) => all.find((candidate) => candidate.key === key))
    .filter((candidate): candidate is ListProperty => candidate !== undefined);
  const helps = helped && property.help !== "";
  const described = helps || refused !== undefined ? `${id}-help` : undefined;
  const swap = (chosen: string) => {
    const { [property.key]: _, ...rest } = item;
    onChange({ ...rest, [chosen]: "" });
  };
  return (
    <div className="property">
      {choices.length > 1 ? (
        <select
          className="input small"
          aria-label="What the item sets"
          value={property.key}
          disabled={disabled}
          onChange={(event) => swap(event.target.value)}
        >
          {choices.map((choice) => (
            <option key={choice.key} value={choice.key}>
              {choice.label}
            </option>
          ))}
        </select>
      ) : (
        <label htmlFor={id}>
          {property.label}
          {property.required && <span className="required"> *</span>}
        </label>
      )}
      <ValueInput
        id={id}
        kind={property.kind}
        narrow
        name={choices.length > 1 ? property.label : undefined}
        value={item[property.key]}
        options={property.options}
        placeholder={property.placeholder}
        disabled={disabled}
        described={described}
        invalid={refused !== undefined}
        onChange={(next) => onChange({ ...item, [property.key]: next })}
      />
      {refused !== undefined ? (
        <p className="field-error" id={described} role="alert">
          {refused}
        </p>
      ) : (
        helps && (
          <p className="field-help" id={described}>
            {property.help}
          </p>
        )
      )}
    </div>
  );
}
