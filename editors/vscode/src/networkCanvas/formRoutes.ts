// Host-only wiring for specification 25 §5.9. Only Rust's latest drawing supplies
// the form, project path, transport and schema for a node. Credentials never
// cross the webview boundary. Rust rechecks the supplied facts on submission.
import type { CommSchemaResponse } from "../communication/schemaForm";
import type { RuntimeTarget } from "../runtimeTarget";
import type { CanvasFormScope, CanvasLiveRuntime, CanvasTopologyAnswer } from "./canvasCommands";

export interface FormRoute {
  readonly scope?: CanvasFormScope;
  readonly schema?: CommSchemaResponse;
  readonly project?: string;
  readonly runtime?: CanvasLiveRuntime;
}

export type RouteFor = (message: Record<string, unknown>) => FormRoute;

export function formRoutes(answer: CanvasTopologyAnswer, transports: readonly Pick<RuntimeTarget, "endpoint" | "authToken">[]): RouteFor {
  const targets = new Map(transports.map(t => [t.endpoint, t]));
  const routes = new Map<string, FormRoute>();
  for (const scope of Object.values(answer.form_scopes ?? {})) {
    const target = scope.endpoint ? targets.get(scope.endpoint) : undefined;
    const route: FormRoute = {
      scope,
      project: scope.project_dir ?? undefined,
      schema: answer.add_options?.[scope.runtime_id]?.schema,
      runtime: target?.endpoint ? { endpoint: target.endpoint, token: target.authToken } : undefined,
    };
    routes.set(scope.runtime_id, route);
    for (const id of Object.keys(scope.connections)) routes.set(id, route);
  }
  return (message) => {
    const id = message.connection ?? message.runtimeId ?? message.runtime_id ?? message.target;
    return typeof id === "string" ? routes.get(id) ?? {} : {};
  };
}
