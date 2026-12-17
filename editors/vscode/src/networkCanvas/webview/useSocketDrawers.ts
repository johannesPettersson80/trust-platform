import { useCallback, useEffect } from "react";
import type { SocketTrafficTarget } from "../fleetModel";
import type { CanvasDrawerRoutes } from "./CanvasDrawerRouter";
import type { InspectorNode } from "./NodeInspector";
import { useSocketDiagnosis } from "./useSocketDiagnosis";
import { useSocketTraffic } from "./useSocketTraffic";

type Post = (message: Record<string, unknown>) => void;

/**
 * A socket block's drawers (specification 25 §5.13): its traffic or its diagnosis, one at a time, opened from its
 * node's inspector. `handleMessage` takes the extension's answers to either.
 */
export function useSocketDrawers(post: Post) {
  const traffic = useSocketTraffic(post);
  const diagnosis = useSocketDiagnosis(post);
  const { open: openTraffic, close: closeTraffic, handleMessage: handleTraffic } = traffic;
  const { open: openDiagnosis, close: closeDiagnosis, handleMessage: handleDiagnosis } = diagnosis;
  const handleMessage = useCallback(
    (message: unknown) => handleTraffic(message) || handleDiagnosis(message),
    [handleTraffic, handleDiagnosis],
  );
  const onTraffic = useCallback(
    (node: InspectorNode) => {
      closeDiagnosis();
      openTraffic(node.id, String(node.data.name ?? ""), node.data.traffic as SocketTrafficTarget);
    },
    [closeDiagnosis, openTraffic],
  );
  const onDiagnose = useCallback(
    (node: InspectorNode) => {
      closeTraffic();
      openDiagnosis(node.id, String(node.data.name ?? ""), node.data.traffic as SocketTrafficTarget);
    },
    [closeTraffic, openDiagnosis],
  );
  return { traffic, diagnosis, handleMessage, onTraffic, onDiagnose };
}

/**
 * The open drawer's route while its node is selected. A drawer belongs to its node's inspector: it closes when another
 * node is selected or the node is gone.
 */
export function useSocketDrawerRoutes(
  { traffic, diagnosis }: ReturnType<typeof useSocketDrawers>,
  selectedNodeId: string | undefined,
): Pick<CanvasDrawerRoutes, "traffic" | "diagnosis"> {
  const trafficNodeId = traffic.view?.nodeId;
  const diagnosisNodeId = diagnosis.view?.nodeId;
  const { close: closeTraffic } = traffic;
  const { close: closeDiagnosis } = diagnosis;
  useEffect(() => {
    if (trafficNodeId !== undefined && trafficNodeId !== selectedNodeId) {
      closeTraffic();
    }
    if (diagnosisNodeId !== undefined && diagnosisNodeId !== selectedNodeId) {
      closeDiagnosis();
    }
  }, [closeTraffic, closeDiagnosis, selectedNodeId, trafficNodeId, diagnosisNodeId]);
  const routes: Pick<CanvasDrawerRoutes, "traffic" | "diagnosis"> = {};
  if (traffic.view && trafficNodeId === selectedNodeId) {
    routes.traffic = { view: traffic.view, onRefresh: traffic.refresh, onSave: traffic.save, onClose: traffic.close };
  }
  if (diagnosis.view && diagnosisNodeId === selectedNodeId) {
    routes.diagnosis = { view: diagnosis.view, onAgain: diagnosis.again, onClose: diagnosis.close };
  }
  return routes;
}
