import {
  useCallback,
  useMemo,
  useState,
  type Dispatch,
  type SetStateAction,
} from "react";

import type { Node } from "@xyflow/react";
import type { BrowseSource } from "./browseSessionModel";
import type { DiscoverCandidate } from "../offlineComm";
import type { DiscoveredAdsFacts } from "../canvasCommands";
import { browseAction } from "./browseActions";
import {
  buildDiscoverOrigins,
  draftForDiscoveredCandidate,
  hostForDiscoveredRuntime,
  type DeviceDraft,
} from "./discoverPaneModel";
import { useDiscoverySession } from "./useDiscoverySession";

export function useDiscoverPaneLifecycle(
  post: (message: unknown) => void
) {
  const session = useDiscoverySession(post);
  const [open, setOpen] = useState(false);

  const close = useCallback(() => {
    session.close();
    setOpen(false);
  }, [session.close]);

  const show = useCallback(() => setOpen(true), []);
  const toggle = useCallback(() => {
    if (open) {
      close();
    } else {
      setOpen(true);
    }
  }, [close, open]);

  return {
    ...session,
    open,
    show,
    close,
    toggle,
  };
}

export function useDiscoverActions({
  nodes,
  discoveredAds,
  post,
  openBrowse,
  clearApplyResult,
  close,
  setSelectedId,
  setDraft,
  setEditMode,
}: {
  nodes: readonly Node[];
  /** What the server says about each ADS device of the last search (`trust-lsp.devicesTopology`). */
  discoveredAds: readonly DiscoveredAdsFacts[];
  post: (message: unknown) => void;
  openBrowse: (
    protocol: string,
    target: Record<string, unknown>,
    label: string,
    source: BrowseSource
  ) => void;
  clearApplyResult: () => void;
  close: () => void;
  setSelectedId: Dispatch<SetStateAction<string | undefined>>;
  setDraft: Dispatch<SetStateAction<DeviceDraft | undefined>>;
  setEditMode: Dispatch<SetStateAction<boolean>>;
}) {
  const origins = useMemo(() => buildDiscoverOrigins(nodes), [nodes]);
  const factsOf = useCallback(
    (candidate: DiscoverCandidate) =>
      discoveredAds.find((facts) => facts.id === candidate.id),
    [discoveredAds]
  );
  const isOnCanvas = useCallback(
    (candidate: DiscoverCandidate) =>
      candidate.protocol === "ads" && factsOf(candidate)?.on_canvas === true,
    [factsOf]
  );
  // Why a result cannot be added now is the server's (`trust-lsp.devicesTopology`).
  const disabledReason = useCallback(
    (candidate: DiscoverCandidate) => factsOf(candidate)?.disabled_reason,
    [factsOf]
  );

  // Both entry points carry a destination chosen by Rust. Only advanced
  // finds use the accompanying facts from that scan, never a prior scan's.
  const open = useCallback(
    (draft: DeviceDraft, label: string) => {
      clearApplyResult();
      close();
      setSelectedId(undefined);
      if (browseAction(draft.protocol)?.mode === "tags") {
        openBrowse(draft.protocol, draft.prefillParams ?? {}, label || draft.protocol, { runtimeId: draft.runtimeId });
        return;
      }
      setDraft(draft);
    },
    [clearApplyResult, close, openBrowse, setDraft, setSelectedId]
  );

  const add = useCallback(
    (candidate: DiscoverCandidate) => {
      const facts = factsOf(candidate);
      const draft = draftForDiscoveredCandidate(candidate, facts, nodes);
      const imported = facts?.imported_ads_symbols ?? [];
      const prefillParams = candidate.protocol === "ads" && imported.length > 0
        ? { ...candidate.params, imported_ads_symbols: imported }
        : candidate.params;
      open({ ...draft, prefillParams }, candidate.label);
    },
    [factsOf, nodes, open]
  );

  const adopt = useCallback(
    (candidate: DiscoverCandidate) => {
      const host = hostForDiscoveredRuntime(factsOf(candidate));
      if (host) {
        post({ type: "addHost", endpoint: host.endpoint, label: host.label });
      }
      close();
      setEditMode(false);
    },
    [close, factsOf, post, setEditMode]
  );

  return { origins, add, open, isOnCanvas, disabledReason, adopt };
}
