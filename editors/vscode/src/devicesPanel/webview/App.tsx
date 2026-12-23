// The Devices & Connections panel (specification 25 §5.11): the toolbar, the canvas or
// the list, the panel of the chosen item, and the window that adds something. It keeps what the
// user looks at and typed; everything that is shown or done comes from Rust.

import React from "react";

import { Actions } from "./ActionButton";
import { ActivityView } from "./ActivityView";
import { AddWindow } from "./AddWindow";
import type { Bridge, Memory } from "./bridge";
import { BrowsePane } from "./BrowsePane";
import { Canvas, NO_MEMORY, type Reveal } from "./canvas/Canvas";
import { type Looking, type Shell, useEngine } from "./engine";
import { type Equipment, equipmentAfter, equipmentName, EquipmentPanel } from "./EquipmentPanel";
import { type Drafts, FormView } from "./FormView";
import type { Form } from "./formTypes";
import { BottomBar, SidePanel, Waiting, WIDTH } from "./Frame";
import { IssuesPanel } from "./IssuesPanel";
import { chosenItem, ItemPanel, type Tab } from "./ItemPanel";
import { ListView } from "./ListView";
import { ItemMenu, type MenuAt } from "./Menu";
import { PlantWindow } from "./plant/PlantWindow";
import { ProjectPanel } from "./ProjectPanel";
import { SearchOptions } from "./SearchOptions";
import type { SettingsDrafts } from "./settings";
import { SettingsView } from "./SettingsView";
import { Shelf } from "./Shelf";
import type { TypedTargets } from "./shelfTypes";
import { Toolbar } from "./Toolbar";
import type { Action, PaneRequest } from "./types";

/** What the right side shows. */
type Side =
  | { kind: "item"; id: string; tab: Tab; find?: string }
  | { kind: "project" }
  | { kind: "form"; form: Form; back?: string }
  | { kind: "browse"; back?: string }
  | { kind: "issues" }
  | { kind: "equipment" }
  | { kind: "search_options" };

/** How many found things that were put aside the panel remembers. */
const MOST_PUT_ASIDE = 200;

/** The window that adds something, for one runtime when it was opened from that runtime. */
interface Adding {
  runtime?: string;
  form?: Form;
}

/** The window that sets up a simulated plant; each opening reads the plant again. */
interface Planting {
  runtime: string;
  plant?: string;
  opening: number;
}

export function App({ bridge }: { bridge: Bridge }) {
  const [memory, setMemory] = React.useState<Memory>({});
  const [query, setQuery] = React.useState("");
  const [side, setSide] = React.useState<Side | undefined>(undefined);
  const [adding, setAdding] = React.useState<Adding | undefined>(undefined);
  const [planting, setPlanting] = React.useState<Planting | undefined>(undefined);
  /** The equipment of an HMI page whose connections are open beside the devices. */
  const [equipment, setEquipment] = React.useState<Equipment | undefined>(undefined);
  const [reveal, setReveal] = React.useState<Reveal | undefined>(undefined);
  const [menu, setMenu] = React.useState<MenuAt | undefined>(undefined);
  /** What the user typed into the forms, so that a look at another item loses nothing. */
  const drafts = React.useRef<Drafts>(new Map()).current;
  const settingsDrafts = React.useRef<SettingsDrafts>(new Map()).current;
  /** The addresses that the user typed for a search. */
  const [targets, setTargets] = React.useState<TypedTargets>({ hosts: "", cidr: "" });
  const selected = side?.kind === "item" ? side.id : undefined;
  const hidden = memory.hidden ?? [];
  const looking: Looking = {
    search: query,
    hidden_protocols: hidden,
    selected,
    adding_to: adding?.runtime,
    look_around: true,
    dismissed: memory.dismissed ?? [],
    search_options: side?.kind === "search_options",
  };

  const remember = (change: Memory) => {
    const next = { ...memory, ...change };
    setMemory(next);
    bridge.remember(next);
  };
  const select = (id: string | undefined) =>
    setSide((current) =>
      id === undefined
        ? undefined
        : {
            kind: "item",
            id,
            tab: current?.kind === "item" && current.id === id ? current.tab : "overview",
          },
    );
  const show = (item: string, tab: Tab = "overview", find?: string) => {
    setSide({ kind: "item", id: item, tab, find });
    setReveal({ item });
  };
  const close = () =>
    setSide((current) =>
      current !== undefined && "back" in current && current.back !== undefined
        ? { kind: "item", id: current.back, tab: "overview" }
        : undefined,
    );
  const openPane = (pane: PaneRequest) => {
    switch (pane.kind) {
      case "add":
        setAdding({ runtime: pane.runtime });
        break;
      case "search_options":
        setAdding(undefined);
        setSide({ kind: "search_options" });
        break;
      case "browse":
        setAdding(undefined);
        engine.openBrowse(pane.request);
        setSide((current) => ({
          kind: "browse",
          back: current?.kind === "item" ? current.id : undefined,
        }));
        break;
      case "issues":
        setSide({ kind: "issues" });
        break;
      case "plant":
        setAdding(undefined);
        engine.leave("plant");
        setPlanting((before) => ({
          runtime: pane.runtime,
          plant: pane.plant,
          opening: (before?.opening ?? 0) + 1,
        }));
        break;
      default:
        break;
    }
  };
  const shell: Shell = {
    openForm(form) {
      if (adding !== undefined) {
        setAdding({ ...adding, form });
      } else {
        setSide((current) => ({
          kind: "form",
          form,
          back:
            current?.kind === "item"
              ? current.id
              : current?.kind === "form"
                ? current.back
                : undefined,
        }));
      }
    },
    closePane() {
      if (planting !== undefined) {
        setPlanting(undefined);
      } else if (adding !== undefined) {
        setAdding(undefined);
      } else {
        close();
      }
    },
    ui(op) {
      switch (op.kind) {
        case "focus":
          return show(op.item);
        case "settings":
          return show(op.item, "settings", op.find);
        case "open":
          return openPane(op.pane);
        case "refresh":
          return engine.refresh();
        default:
          return shell.closePane(undefined);
      }
    },
    searching: () => remember({ dismissed: [] }),
  };
  const engine = useEngine(bridge, looking, shell);
  const { view, closeBrowse, leave } = engine;
  const choosing = side?.kind === "browse";
  React.useEffect(() => {
    if (!choosing) {
      closeBrowse();
      leave("browse");
    }
  }, [choosing, closeBrowse, leave]);
  const filling = adding?.form?.id ?? (side?.kind === "form" ? side.form.id : undefined);
  React.useEffect(
    () => (filling === undefined ? undefined : () => leave(`form:${filling}`)),
    [filling, leave],
  );

  /** The search that VS Code asked for before there was a panel to show it. */
  const wanted = React.useRef(false);
  const discover = () => {
    wanted.current = view === undefined;
    if (view !== undefined) {
      engine.run(view.toolbar.discover);
    }
  };
  React.useEffect(() => {
    if (wanted.current) {
      discover();
    }
  });
  const heard = React.useRef({ show, openPane, discover });
  heard.current = { show, openPane, discover };
  React.useEffect(
    () =>
      bridge.listen((message) => {
        if (message.type === "memory") {
          setMemory(message.memory);
        } else if (message.type === "refresh") {
          engine.refresh();
        } else if (message.type === "say") {
          engine.say(message.notice);
        } else if (message.type === "equipment") {
          setEquipment((before) => equipmentAfter(before, message));
          if (message.details === undefined && message.error === undefined && message.applied === undefined) {
            setSide({ kind: "equipment" });
          }
        } else if (message.item !== undefined) {
          heard.current.show(message.item, message.tab as Tab | undefined);
        } else if (message.pane === "discover") {
          heard.current.discover();
        } else if (message.pane !== undefined) {
          heard.current.openPane({ kind: message.pane });
        }
      }),
    [bridge],
  );
  React.useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      // The window of a plant asks before it closes over something that is not saved.
      if (event.key === "Escape" && !event.defaultPrevented && planting === undefined) {
        if (adding !== undefined) {
          setAdding(undefined);
        } else {
          close();
        }
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [adding, planting]);

  if (view === undefined) {
    return (
      <main className="dc">
        <Waiting trouble={engine.trouble} onAgain={engine.refresh} />
      </main>
    );
  }
  const chosen = chosenItem(view, selected);
  const pane = paneOf(side);
  const noticeOf = (name: string | undefined) =>
    engine.notices.find((notice) => notice.pane === name);
  const pendingOf = (name: string | undefined) =>
    engine.pending.find((item) => item.pane === name);
  /** The button that runs in a pane now. */
  const runningIn = (name: string | undefined) => {
    const working = pendingOf(name);
    return working === undefined ? undefined : (working.action ?? "");
  };
  /** The buttons of a pane, whose results come back to it. */
  const runIn = (name: string | undefined) => (action: Action, values?: Record<string, unknown>) =>
    engine.run(action, values, name);
  /** The buttons on the canvas, whose results go to the panel of the item that they are on. */
  const runOn = (item: string | undefined) =>
    runIn(item === undefined ? undefined : `inspector:${item}`);
  const own = [
    pane,
    adding?.form === undefined ? "add" : `form:${adding.form.id}`,
    planting === undefined ? undefined : "plant",
  ];
  const elsewhere = engine.notices.filter((notice) => !own.includes(notice.pane));
  return (
    <main className="dc">
      <Toolbar
        view={view}
        query={query}
        list={memory.list === true}
        onQuery={setQuery}
        onHidden={(protocols) => remember({ hidden: protocols })}
        onList={(list) => remember({ list })}
        onProject={(root) => {
          settingsDrafts.clear();
          setSide(undefined);
          bridge.choose(root);
        }}
        onProjectSettings={() => setSide({ kind: "project" })}
        onShow={(item) => show(item)}
        onAction={engine.run}
      />
      {view.banner !== undefined && (
        <section className="banner" data-tone={view.banner.tone} role="status">
          <span>{view.banner.text}</span>
          <Actions actions={view.banner.actions} className="row" onAction={engine.run} />
        </section>
      )}
      <div className="body">
        <div className="stage">
          <div className="scene">
            {view.no_project !== undefined ? (
              <div className="waiting">
                <strong>{view.no_project.text}</strong>
                <Actions actions={view.no_project.actions} className="row" onAction={engine.run} />
              </div>
            ) : memory.list === true ? (
              <ListView view={view} selected={selected} onSelect={select} />
            ) : (
              <Canvas
                key={view.project.root}
                view={view}
                memory={memory.canvas ?? NO_MEMORY}
                selected={selected}
                reveal={reveal}
                busy={(item) => runningIn(`inspector:${item}`)}
                onMemory={(canvas) => remember({ canvas })}
                onSelect={select}
                onAction={(action, item, at) => {
                  if (action.enabled && action.confirm === undefined) {
                    runOn(item)(action);
                  } else {
                    setMenu({ ...at, item, title: action.label, actions: [action] });
                  }
                }}
                onMenu={(item, at) => {
                  const asked = chosenItem(view, item);
                  if (asked !== undefined && asked.menu.length > 0) {
                    setMenu({ ...at, item, title: asked.inspector.title, actions: asked.menu });
                  }
                }}
                onAdd={(slot, item, at) => {
                  const [only, ...others] = slot.actions;
                  if (others.length > 0 || only?.enabled === false) {
                    setMenu({ ...at, item, title: slot.label, actions: slot.actions });
                  } else if (only !== undefined) {
                    runOn(item)(only);
                  }
                }}
              />
            )}
            {equipment !== undefined && side?.kind !== "equipment" && (
              <button
                type="button"
                className="button equipment-back"
                onClick={() => setSide({ kind: "equipment" })}
              >
                Connections of {equipmentName(equipment.instance)}
              </button>
            )}
          </div>
          {view.shelf.open && (
            <Shelf
              shelf={view.shelf}
              onAction={runIn("shelf")}
              onMenu={setMenu}
              onPutAside={(cards) =>
                remember({
                  dismissed: [...(memory.dismissed ?? []), ...cards].slice(-MOST_PUT_ASIDE),
                })
              }
            />
          )}
        </div>
        {side !== undefined && (side.kind !== "item" || chosen !== undefined) && (
          <SidePanel
            width={memory.width ?? WIDTH.normal}
            onWidth={(width) => remember({ width })}
          >
            {side.kind === "item" && chosen !== undefined && (
              <ItemPanel
                key={side.id}
                item={chosen}
                tab={side.tab}
                settings={
                  chosen.inspector.settings === true ? (
                    <SettingsView
                      key={side.id}
                      bridge={bridge}
                      item={side.id}
                      drafts={settingsDrafts}
                      find={side.find}
                      onWritten={(renamed) => {
                        if (renamed !== undefined) {
                          setSide({ kind: "item", id: renamed, tab: "settings" });
                        }
                        engine.refresh();
                      }}
                      onAction={runIn(pane)}
                    />
                  ) : undefined
                }
                activity={
                  chosen.inspector.activity === true ? (
                    <ActivityView key={side.id} bridge={bridge} item={side.id} />
                  ) : undefined
                }
                explanations={view.explanations}
                notice={noticeOf(pane)}
                pending={pendingOf(pane)}
                onTab={(tab) => setSide({ ...side, tab })}
                onShow={(item) => show(item)}
                onAction={runIn(pane)}
                onDismiss={engine.dismiss}
                onClose={() => setSide(undefined)}
              />
            )}
            {side.kind === "project" && (
              <ProjectPanel name={view.project.name} onClose={() => setSide(undefined)}>
                <SettingsView
                  key={view.project.root}
                  bridge={bridge}
                  drafts={settingsDrafts}
                  onWritten={() => engine.refresh()}
                  onAction={runIn(pane)}
                />
              </ProjectPanel>
            )}
            {side.kind === "equipment" && equipment !== undefined && (
              <EquipmentPanel
                key={equipment.instance}
                equipment={equipment}
                bridge={bridge}
                onClose={() => {
                  bridge.equipment({ verb: "close" });
                  setEquipment(undefined);
                  setSide(undefined);
                }}
              />
            )}
            {side.kind === "issues" && (
              <IssuesPanel
                issues={view.issues}
                onAction={runIn(pane)}
                onClose={() => setSide(undefined)}
              />
            )}
            {side.kind === "search_options" && view.search_options !== undefined && (
              <SearchOptions
                options={view.search_options}
                typed={targets}
                notice={noticeOf(pane)}
                onTyped={setTargets}
                onAction={runIn(pane)}
                onDismiss={engine.dismiss}
                onClose={close}
              />
            )}
            {side.kind === "form" && (
              <FormView
                key={side.form.id}
                form={side.form}
                notice={noticeOf(pane)}
                pending={pendingOf(pane)}
                drafts={drafts}
                onAction={runIn(pane)}
                onDismiss={engine.dismiss}
                onClose={close}
              />
            )}
            {side.kind === "browse" &&
              (engine.browse === undefined ? (
                <Waiting />
              ) : (
                <BrowsePane
                  key={engine.browse.subtitle}
                  browse={engine.browse}
                  notice={noticeOf(pane)}
                  busy={runningIn(pane)}
                  onAction={runIn(pane)}
                  onOpenGroup={engine.openGroup}
                  onDismiss={engine.dismiss}
                  onClose={close}
                />
              ))}
          </SidePanel>
        )}
      </div>
      <BottomBar
        view={view}
        notices={elsewhere}
        trouble={engine.trouble}
        onAction={engine.run}
        onDismiss={engine.dismiss}
      />
      {adding !== undefined && (
        <AddWindow
          view={view}
          runtime={adding.runtime}
          form={adding.form}
          notice={noticeOf(own[1]) ?? noticeOf("add")}
          pending={pendingOf(own[1])}
          drafts={drafts}
          onForm={(form) => setAdding({ ...adding, form })}
          onAction={runIn(own[1])}
          onMenu={setMenu}
          onDismiss={engine.dismiss}
          onClose={() => setAdding(undefined)}
        />
      )}
      {planting !== undefined && (
        <PlantWindow
          key={planting.opening}
          bridge={bridge}
          runtime={planting.runtime}
          plant={planting.plant}
          notice={noticeOf("plant")}
          pending={pendingOf("plant")}
          onAction={runIn("plant")}
          onDismiss={engine.dismiss}
          onClose={() => {
            leave("plant");
            setPlanting(undefined);
          }}
        />
      )}
      {menu !== undefined && (
        <ItemMenu
          menu={menu}
          onAction={menu.item === undefined && adding !== undefined ? runIn(own[1]) : runOn(menu.item)}
          onClose={() => setMenu(undefined)}
        />
      )}
    </main>
  );
}

/** The name by which Rust addresses a result to the pane at the right. */
function paneOf(side: Side | undefined): string | undefined {
  switch (side?.kind) {
    case "item":
      return `inspector:${side.id}`;
    case "form":
      return `form:${side.form.id}`;
    default:
      return side?.kind;
  }
}
