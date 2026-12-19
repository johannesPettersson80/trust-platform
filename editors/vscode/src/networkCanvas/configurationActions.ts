import { getSelectedRuntimeId } from "../selectedRuntime";

import type {
  CommApplyResponse,
} from "../communication/schemaForm";
import type { RouteFor } from "./formRoutes";
import {
  presentCanvasReply,
  requestCanvasAct,
  type CanvasReply,
} from "./canvasCommands";

export interface ConfigurationActionDependencies {
  readonly route?: RouteFor;
  readonly commit: (protocol: string, result: CommApplyResponse) => void;
  readonly refresh: () => Promise<void>;
  /** Tells the canvas that a form's request is answered, with the result that it shows, if any, so
   * that the forms' actions work again only where the canvas holds that result (specification 25
   * §5.9). */
  readonly answered: (result: CommApplyResponse | undefined) => void;
}

/**
 * The setup forms' actions. Each one forwards the form to `trust-lsp.devicesCanvasAct`, which
 * converts its values by the schema, checks them and applies, tests or saves them
 * (specification 25 §5.4, §5.9 and §5.10); the form shows the server's result.
 */
export class NetworkCanvasConfigurationActions {
  constructor(private readonly dependencies: ConfigurationActionDependencies) {}

  // Selecting a different card dismisses the previous form's result, even
  // if its reply arrives later with the very same protocol name.
  private resultView = 0;
  dismissResult(): void {
    this.resultView += 1;
  }

  /** `Apply to running runtime`: the form applied at the form's runtime. */
  async apply(message: Record<string, unknown>): Promise<void> {
    await this.answer(async () => {
      const { form, runtime } = this.request(message);
      return requestCanvasAct("comm_apply", form, { runtime });
    });
  }

  /**
   * `Save`, `Remove` and `Disable`: the form written into the owning project's files. A Save sends
   * the form's own action; the add form names none, and the server chooses it.
   */
  async save(
    message: Record<string, unknown>,
    action?: "remove" | "disable"
  ): Promise<void> {
    await this.answer(async () => {
      const { form, project } = this.request(message);
      return requestCanvasAct("comm_save", action ? { ...form, action } : form, { project });
    });
  }

  /** `Test`: the form tested at the form's runtime. */
  async test(message: Record<string, unknown>): Promise<void> {
    await this.answer(async () => {
      const { form, runtime } = this.request(message);
      return requestCanvasAct("comm_test", form, { runtime });
    });
  }

  /**
   * The form as the server reads it: the values typed into it, or saved parameters, and the node
   * of the connection that the inspector's form edits, with the view's word on whether it is the
   * open project's and the parameters that the view gave that node: the ones that the running runtime reported and
   * the ones that the project's files hold.
   */
  private request(message: Record<string, unknown>) {
    const route = this.dependencies.route?.(message);
    const form = {
      protocol: typeof message.protocol === "string" ? message.protocol : "",
      action: typeof message.action === "string" ? message.action : "",
      connection: typeof message.connection === "string" ? message.connection : undefined,
      project: message.project === true,
      form_scope: route?.scope ?? null,
      run_target: getSelectedRuntimeId(),
      target: message.target,
      runtime_id: typeof message.runtimeId === "string" ? message.runtimeId : undefined,
      values: isRecord(message.values) ? message.values : undefined,
      params: isRecord(message.params) ? message.params : undefined,
      expected_params: isRecord(message.expectedParams) ? message.expectedParams : undefined,
      project_params: isRecord(message.projectParams) ? message.projectParams : undefined,
      schema: route?.schema,
    };
    return { form, project: route?.project, runtime: route?.runtime };
  }

  /**
   * Sends a form's request and shows its answer: the result in the form and the canvas read again.
   * Then, also when the request failed or sent nothing, it tells the canvas that the request is
   * answered, with the result (specification 25 §5.9), and only then shows a notice, which stays
   * until the user closes it.
   */
  private async answer(request: () => Promise<CanvasReply | undefined>): Promise<void> {
    const view = this.resultView;
    let reply: CanvasReply | undefined;
    let result: CommApplyResponse | undefined;
    try {
      reply = await request();
      result =
        reply && isRecord(reply.result) ? (reply.result as unknown as CommApplyResponse) : undefined;
      if (result && view === this.resultView) {
        this.dependencies.commit(result.protocol, result);
      }
      if (reply?.refresh) {
        await this.dependencies.refresh();
      }
    } finally {
      this.dependencies.answered(view === this.resultView ? result : undefined);
    }
    if (reply) {
      await presentCanvasReply(reply);
    }
  }
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return Boolean(value) && typeof value === "object" && !Array.isArray(value);
}
