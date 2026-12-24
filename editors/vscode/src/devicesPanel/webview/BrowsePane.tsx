// The choice of what the program uses of a device (specification 25 §5.4): the variables of a
// server or a controller, the channels of a bus, or what a server publishes. Rust reads the device,
// says what can be chosen and what helps when it cannot be read, and saves the choice. The pane
// keeps what the user ticked and typed until then.

import React from "react";
import { ArrowRight, ChevronDown, ChevronRight, RefreshCw, Search, X } from "lucide-react";

import { ActionButton, Actions } from "./ActionButton";
import { Suggestions, ValueInput } from "./Field";
import type { Notice } from "./formTypes";
import { Facts, NoticeBox } from "./ItemPanel";
import { Name } from "./look";
import type {
  Action,
  BrowsePart,
  BrowseView,
  ErrorBox,
  LoginField,
  PortInput,
  RouteHelp,
  SaveButton,
  SearchBox,
  TreeNode,
} from "./types";

type Values = Record<string, unknown>;
type Run = (action: Action, values?: Values) => void;

const isGroup = (node: TreeNode) =>
  node.children.length > 0 || node.open !== undefined || node.note !== undefined;

/** The entries of a tree, without its groups. */
export function entries(nodes: TreeNode[]): TreeNode[] {
  return nodes.flatMap((node) => (isGroup(node) ? entries(node.children) : [node]));
}

function matches(nodes: TreeNode[], query: string): TreeNode[] {
  const needle = query.trim().toLowerCase();
  return entries(nodes).filter((node) =>
    `${node.name}\n${node.path}\n${node.variable ?? ""}`.toLowerCase().includes(needle),
  );
}

/** What stands beside the button for `add` new entries and `remove` that go. */
export function changesText(save: SaveButton, add: number, remove: number): string {
  const counted = ([one, many]: [string, string], count: number) =>
    count === 1 ? one : many.replace("{count}", String(count));
  if (add > 0 && remove > 0) {
    return save.both[add === 1 ? 0 : 1].replace("{add}", String(add)).replace("{remove}", String(remove));
  }
  return remove > 0
    ? counted(save.remove, remove)
    : add > 0
      ? counted(save.add, add)
      : save.unchanged;
}

export function BrowsePane({
  browse,
  notice,
  busy,
  onAction,
  onOpenGroup,
  onDismiss,
  onClose,
}: {
  browse: BrowseView;
  notice?: Notice;
  /** The action of this pane that runs. */
  busy?: string;
  onAction: Run;
  /** The user opened a group whose content was not read yet. */
  onOpenGroup: (node: string) => void;
  onDismiss: (notice: Notice) => void;
  onClose: () => void;
}) {
  /** The entries whose tick the user changed. */
  const [changed, setChanged] = React.useState<ReadonlySet<string>>(new Set<string>());
  const [writable, setWritable] = React.useState(false);
  const [query, setQuery] = React.useState("");
  const all = browse.parts.flatMap((part) => entries(part.nodes));
  const touched = all.filter((node) => changed.has(node.key));
  const add = touched.filter((node) => !node.used).map((node) => node.key);
  const remove = touched.filter((node) => node.used).map((node) => node.key);
  const tree: TreeProps = {
    changed,
    disabled: busy !== undefined,
    onTick: (node) =>
      setChanged((current) => {
        const next = new Set(current);
        if (!next.delete(node.key)) {
          next.add(node.key);
        }
        return next;
      }),
    onOpenGroup,
  };
  const { save, search } = browse;
  /** A question about the choice is answered first: its button saves it, and `Save` would only ask again. */
  const asks = notice?.actions.some((action) => action.emphasis === "primary") === true;
  const chosen = { add, remove, writable };
  return (
    <>
      <header className="side-head">
        <div className="card-text">
          <h2 title={browse.title}>{browse.title}</h2>
          <span className="card-sub" title={browse.subtitle}>
            {browse.subtitle}
          </span>
        </div>
        {browse.again !== undefined && (
          <button
            type="button"
            className="quiet-icon"
            aria-label={browse.again.label}
            title={browse.again.label}
            onClick={() => browse.again !== undefined && onAction(browse.again)}
          >
            <RefreshCw size={15} aria-hidden="true" />
          </button>
        )}
        <button
          type="button"
          className="quiet-icon"
          aria-label={browse.close_label}
          title={browse.close_label}
          onClick={onClose}
        >
          <X size={16} aria-hidden="true" />
        </button>
      </header>
      <div className="side-body">
        {browse.hint !== undefined && <p className="hint">{browse.hint}</p>}
        {browse.error !== undefined && (
          <Problem error={browse.error} notice={notice} busy={busy} onAction={onAction} />
        )}
        {search !== undefined && <FindBox search={search} value={query} onChange={setQuery} />}
        {search !== undefined && query.trim() !== "" ? (
          <Found search={search} nodes={browse.parts.flatMap((part) => part.nodes)} query={query} {...tree} />
        ) : (
          browse.parts.map((part) => (
            <Part key={part.id} part={part} notice={notice} busy={busy} onAction={onAction} {...tree} />
          ))
        )}
        {browse.port !== undefined && (
          <PortField port={browse.port} notice={notice} busy={busy} onAction={onAction} />
        )}
        {(save !== undefined || notice !== undefined) && (
          <div className="form-foot">
            {notice !== undefined && (
              <NoticeBox
                notice={notice}
                onAction={(action) => onAction(action, chosen)}
                onDismiss={() => onDismiss(notice)}
              />
            )}
            {browse.write !== undefined && add.length > 0 && (
              <div className="field" data-switch="true">
                <div className="field-name">
                  <label htmlFor="writable">{browse.write.label}</label>
                </div>
                <ValueInput
                  id="writable"
                  kind="boolean"
                  value={writable}
                  options={[]}
                  described="writable-help"
                  disabled={busy !== undefined}
                  onChange={(value) => setWritable(value === true)}
                />
                <p className="field-help" id="writable-help">
                  {browse.write.help}
                </p>
              </div>
            )}
            {save?.note !== undefined && <p className="field-help">{save.note}</p>}
            {save !== undefined && (
              <div className="form-buttons">
                <span className="counted" role="status">
                  {save.action.reason ?? changesText(save, add.length, remove.length)}
                </span>
                <span className="spacer" />
                {!asks && (
                  <ActionButton
                    action={{ ...save.action, enabled: save.action.enabled && touched.length > 0 }}
                    busy={busy}
                    onAction={(action) => onAction(action, chosen)}
                  />
                )}
              </div>
            )}
          </div>
        )}
      </div>
    </>
  );
}

interface TreeProps {
  changed: ReadonlySet<string>;
  disabled: boolean;
  onTick: (node: TreeNode) => void;
  onOpenGroup: (node: string) => void;
}

function Part({
  part,
  notice,
  busy,
  onAction,
  ...tree
}: {
  part: BrowsePart;
  notice?: Notice;
  busy?: string;
  onAction: Run;
} & TreeProps) {
  const content = (
    <>
      {part.error !== undefined && (
        <Problem error={part.error} notice={notice} busy={busy} onAction={onAction} />
      )}
      {part.route !== undefined && (
        <Route route={part.route} notice={notice} busy={busy} onAction={onAction} />
      )}
      {part.empty_text !== undefined && (
        <p className={part.empty_text.endsWith("…") ? "working" : "empty"} role="status">
          {part.empty_text}
        </p>
      )}
      {part.nodes.length > 0 && <Tree nodes={part.nodes} {...tree} />}
      {part.hint !== undefined && <p className="hint">{part.hint}</p>}
    </>
  );
  return part.title === undefined ? (
    content
  ) : (
    <section className="port">
      <Group title={part.title} note={part.note} open>
        <div>{content}</div>
      </Group>
    </section>
  );
}

function Tree({ nodes, depth = 0, ...tree }: { nodes: TreeNode[]; depth?: number } & TreeProps) {
  return (
    <div className="tags" style={{ "--depth": depth } as React.CSSProperties}>
      {nodes.map((node) =>
        isGroup(node) ? (
          <Group
            key={node.key}
            title={node.name}
            open={node.unfolded}
            onOpen={() => node.open !== undefined && tree.onOpenGroup(node.open)}
          >
            {node.note !== undefined && (
              <p className={node.note.endsWith("…") ? "working inside" : "field-help inside"}>
                {node.note}
              </p>
            )}
            <Tree nodes={node.children} depth={depth + 1} {...tree} />
          </Group>
        ) : (
          <Entry key={node.key} node={node} {...tree} />
        ),
      )}
    </div>
  );
}

function Entry({
  node,
  path = false,
  changed,
  disabled,
  onTick,
}: { node: TreeNode; path?: boolean } & TreeProps) {
  const ticked = node.used !== changed.has(node.key);
  return (
    <label className="tag-row" title={node.path} data-changed={changed.has(node.key) || undefined}>
      <input
        type="checkbox"
        aria-label={node.select_label}
        checked={ticked}
        disabled={disabled || !node.selectable}
        onChange={() => onTick(node)}
      />
      <span className="card-text">
        <strong>
          <Name text={node.name} />
        </strong>
        {path && node.path !== node.name && (
          <span className="card-address">
            <Name text={node.path} />
          </span>
        )}
        {node.variable !== undefined && (ticked || !node.used) && (
          <span className="tag-variable">
            <ArrowRight size={12} aria-hidden="true" />
            <Name text={node.variable} />
          </span>
        )}
        {node.reason !== undefined && <span className="field-help">{node.reason}</span>}
      </span>
      {node.access !== undefined && <span className="field-help">{node.access}</span>}
      {node.type_label !== undefined && <span className="type">{node.type_label}</span>}
    </label>
  );
}

/** What the search found, without the groups, and with the path of each. */
function Found({
  search,
  nodes,
  query,
  ...tree
}: { search: SearchBox; nodes: TreeNode[]; query: string } & TreeProps) {
  const found = matches(nodes, query);
  return found.length === 0 ? (
    <p className="empty">{search.no_match}</p>
  ) : (
    <div className="tags">
      {found.slice(0, search.most).map((node) => (
        <Entry key={node.key} node={node} path {...tree} />
      ))}
      {found.length > search.most && <p className="hint">{search.more}</p>}
    </div>
  );
}

/** A part that opens and closes. */
function Group({
  title,
  note,
  open: atFirst = false,
  onOpen,
  children,
}: {
  title: string;
  note?: string;
  open?: boolean;
  onOpen?: () => void;
  children: React.ReactNode;
}) {
  const [open, setOpen] = React.useState(atFirst);
  const Icon = open ? ChevronDown : ChevronRight;
  return (
    <>
      <button
        type="button"
        className="tag-group"
        aria-expanded={open}
        onClick={() => {
          if (!open) {
            onOpen?.();
          }
          setOpen(!open);
        }}
      >
        <Icon size={15} aria-hidden="true" />
        <span>{title}</span>
        {note !== undefined && <span className="card-state">{note}</span>}
      </button>
      {open && children}
    </>
  );
}

function FindBox({
  search,
  value,
  onChange,
}: {
  search: SearchBox;
  value: string;
  onChange: (value: string) => void;
}) {
  return (
    <div className="find-box">
      <Search size={15} aria-hidden="true" />
      <input
        type="text"
        aria-label={search.placeholder}
        placeholder={search.placeholder}
        value={value}
        onChange={(event) => onChange(event.target.value)}
      />
    </div>
  );
}

/** What went wrong while the device was read, with what helps. */
function Problem({
  error,
  ...login
}: {
  error: ErrorBox;
  notice?: Notice;
  busy?: string;
  onAction: Run;
}) {
  return (
    <section className="problem" data-tone="warning" role="alert">
      <div>
        <strong>{error.title}</strong>
        <p>{error.detail}</p>
        <Login fields={error.fields ?? []} actions={error.actions} {...login} />
      </div>
    </section>
  );
}

function Route({
  route,
  ...login
}: {
  route: RouteHelp;
  notice?: Notice;
  busy?: string;
  onAction: Run;
}) {
  return (
    <section className="problem" data-tone="warning">
      <div>
        <strong>{route.title}</strong>
        <p>{route.text}</p>
        <Facts rows={route.ends} />
        {route.create !== undefined && (
          <Login fields={route.fields} actions={[route.create]} {...login} />
        )}
        {route.files.length > 0 && (
          <details className="fold">
            <summary>{route.by_hand}</summary>
            <Actions
              actions={route.files}
              className="row"
              busy={login.busy}
              onAction={(action) => login.onAction(action)}
            />
          </details>
        )}
      </div>
    </section>
  );
}

/** The fields of a login and its button. What was typed goes with the button and is then forgotten. */
function Login({
  fields,
  actions,
  notice,
  busy,
  onAction,
}: {
  fields: LoginField[];
  actions: Action[];
  notice?: Notice;
  busy?: string;
  onAction: Run;
}) {
  const [values, setValues] = React.useState<Record<string, string>>({});
  const send = (action: Action) => {
    onAction(action, fields.length > 0 ? values : undefined);
    const secrets = new Set(fields.filter((field) => field.secret).map((field) => field.id));
    setValues((typed) =>
      Object.fromEntries(Object.entries(typed).filter(([field]) => !secrets.has(field))),
    );
  };
  return (
    <form
      className="login"
      onSubmit={(event) => {
        event.preventDefault();
        if (actions.length > 0 && busy === undefined) {
          send(actions[0]);
        }
      }}
    >
      {fields.map((field) => {
        const refused = notice?.field_errors.find((error) => error.field === field.id)?.message;
        const name = `login-${field.id}`;
        return (
          <div key={field.id} className="field">
            <div className="field-name">
              <label htmlFor={name}>{field.label}</label>
            </div>
            <ValueInput
              id={name}
              kind={field.secret ? "secret" : "text"}
              value={values[field.id] ?? ""}
              options={[]}
              disabled={busy !== undefined}
              invalid={refused !== undefined}
              described={refused === undefined ? undefined : `${name}-error`}
              onChange={(value) => setValues({ ...values, [field.id]: String(value) })}
            />
            {refused !== undefined && (
              <p className="field-error" id={`${name}-error`}>
                {refused}
              </p>
            )}
          </div>
        );
      })}
      <Actions actions={actions} className="row" busy={busy} onAction={send} />
      {/* Enter sends the login: the buttons above are plain ones. */}
      {fields.length > 0 && <input type="submit" hidden />}
    </form>
  );
}

/** Another port of a controller. */
function PortField({
  port,
  notice,
  busy,
  onAction,
}: {
  port: PortInput;
  notice?: Notice;
  busy?: string;
  onAction: Run;
}) {
  const [typed, setTyped] = React.useState("");
  const refused = notice?.field_errors.find((error) => error.field === "port")?.message;
  const read = (text: string) => onAction(port.read, { port: text });
  return (
    <details className="fold">
      <summary>{port.title}</summary>
      <form
        className="login"
        onSubmit={(event) => {
          event.preventDefault();
          read(typed);
        }}
      >
        <div className="field">
          <div className="field-name">
            <label htmlFor="ads-port">{port.label}</label>
          </div>
          <div className="with-button">
            <ValueInput
              id="ads-port"
              kind="text"
              value={typed}
              options={[]}
              invalid={refused !== undefined}
              described="ads-port-help"
              disabled={busy !== undefined}
              onChange={(value) => setTyped(String(value))}
            />
            <ActionButton action={port.read} busy={busy} onAction={() => read(typed)} />
          </div>
          <p className={refused === undefined ? "field-help" : "field-error"} id="ads-port-help">
            {refused ?? port.help}
          </p>
        </div>
        <Suggestions options={port.suggestions} disabled={busy !== undefined} onChoose={read} />
      </form>
    </details>
  );
}
