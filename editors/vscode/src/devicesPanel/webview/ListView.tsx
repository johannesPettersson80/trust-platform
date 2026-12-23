// The plant as a table (specification 25 §5.13): every item with its state and every fact, for
// sorting and for a plant too large for a picture.

import React from "react";
import { ArrowDown, ArrowUp } from "lucide-react";

import { Badge, Dot, symbolLook } from "./look";
import type { DevicesView } from "./types";

export function ListView({
  view,
  selected,
  onSelect,
}: {
  view: DevicesView;
  selected?: string;
  onSelect: (id: string) => void;
}) {
  const [order, setOrder] = React.useState<{ column: string; down: boolean } | undefined>(undefined);
  // What is chosen in the search or the issues is seen in the list too.
  const chosen = React.useRef<HTMLTableRowElement>(null);
  React.useEffect(() => chosen.current?.scrollIntoView({ block: "nearest" }), [selected]);
  const rows = [...view.list.rows];
  const columns = [...view.list.columns]
    .sort((a, b) => Number(b.id === "name") - Number(a.id === "name"))
    .filter((column) => rows.some((row) => row.cells[column.id] !== undefined));
  if (order !== undefined) {
    rows.sort((a, b) => {
      const [left, right] = [a.cells[order.column] ?? "", b.cells[order.column] ?? ""];
      const compared = left.localeCompare(right, undefined, { numeric: true, sensitivity: "base" });
      return order.down ? -compared : compared;
    });
  }
  return (
    <div className="table">
      <table>
        <thead>
          <tr>
            {columns.map((column) => {
              const sorted = order?.column === column.id ? order : undefined;
              return (
                <th
                  key={column.id}
                  scope="col"
                  aria-sort={
                    sorted === undefined ? "none" : sorted.down ? "descending" : "ascending"
                  }
                >
                  <button
                    type="button"
                    onClick={() =>
                      setOrder(
                        sorted === undefined
                          ? { column: column.id, down: false }
                          : sorted.down
                            ? undefined
                            : { column: column.id, down: true },
                      )
                    }
                  >
                    {column.label}
                    {sorted !== undefined &&
                      (sorted.down ? (
                        <ArrowDown size={13} aria-hidden="true" />
                      ) : (
                        <ArrowUp size={13} aria-hidden="true" />
                      ))}
                  </button>
                </th>
              );
            })}
          </tr>
        </thead>
        <tbody>
          {rows.map((row) => (
            <tr
              key={row.item}
              ref={row.item === selected ? chosen : undefined}
              data-selected={row.item === selected}
              data-dimmed={row.dimmed}
              onClick={() => onSelect(row.item)}
            >
              {columns.map((column) => {
                const text = row.cells[column.id] ?? "";
                if (column.id === "name") {
                  return (
                    <th key={column.id} scope="row">
                      <button type="button" className="row-name" title={text} aria-pressed={row.item === selected}>
                        <Badge look={symbolLook(row.symbol)} size="s" />
                        {text}
                      </button>
                    </th>
                  );
                }
                return (
                  <td key={column.id} title={text}>
                    {column.id === "state" && text !== "" ? (
                      <span className="card-state" data-tone={row.state.tone}>
                        <Dot tone={row.state.tone} live={row.state.live} />
                        <span>{text}</span>
                      </span>
                    ) : (
                      text
                    )}
                  </td>
                );
              })}
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}
