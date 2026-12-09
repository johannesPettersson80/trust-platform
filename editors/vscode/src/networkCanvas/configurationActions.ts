import * as vscode from "vscode";

import type {
  CommApplyResponse,
  CommSchemaResponse,
} from "../communication/schemaForm";
import { resolveRuntimeTarget } from "../runtimeTarget";
import {
  presentCanvasReply,
  requestCanvasAct,
  type CanvasLiveRuntime,
  type CanvasReply,
} from "./canvasCommands";

export interface ConfigurationActionDependencies {
  readonly schema: () => CommSchemaResponse | undefined;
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

  /** `Apply to running runtime`: the form applied at the runtime target. */
  async apply(message: Record<string, unknown>): Promise<void> {
    await this.answer(async () =>
      requestCanvasAct("comm_apply", this.form(message), {
        runtime: await liveRuntime(),
      })
    );
  }

  /**
   * `Save`, `Remove` and `Disable`: the form written into the open project's files. A Save sends
   * the form's own action; the add form names none, and the server chooses it.
   */
  async save(
    message: Record<string, unknown>,
    action?: "remove" | "disable"
  ): Promise<void> {
    await this.answer(async () => {
      const project = vscode.workspace.workspaceFolders?.[0]?.uri.fsPath;
      if (!project) {
        return undefined;
      }
      const form = action ? { ...this.form(message), action } : this.form(message);
      return requestCanvasAct("comm_save", form, { project });
    });
  }

  /** `Test`: the form tested at the runtime target. */
  async test(message: Record<string, unknown>): Promise<void> {
    await this.answer(async () =>
      requestCanvasAct("comm_test", this.form(message), {
        runtime: await liveRuntime(),
      })
    );
  }

  /**
   * The form as the server reads it: the values typed into it, or saved parameters, and the node
   * of the connection that the inspector's form edits, with the view's word on whether it is the
   * open project's and the parameters that the view gave that node: the ones that the running runtime reported and
   * the ones that the project's files hold.
   */
  private form(message: Record<string, unknown>): Record<string, unknown> {
    return {
      protocol: typeof message.protocol === "string" ? message.protocol : "",
      action: typeof message.action === "string" ? message.action : "",
      connection: typeof message.connection === "string" ? message.connection : undefined,
      project: message.project === true,
      runtime_id: typeof message.runtimeId === "string" ? message.runtimeId : undefined,
      values: isRecord(message.values) ? message.values : undefined,
      params: isRecord(message.params) ? message.params : undefined,
      expected_params: isRecord(message.expectedParams) ? message.expectedParams : undefined,
      project_params: isRecord(message.projectParams) ? message.projectParams : undefined,
      schema: this.dependencies.schema(),
    };
  }

  /**
   * Sends a form's request and shows its answer: the result in the form and the canvas read again.
   * Then, also when the request failed or sent nothing, it tells the canvas that the request is
   * answered, with the result (specification 25 §5.9), and only then shows a notice, which stays
   * until the user closes it.
   */
  private async answer(request: () => Promise<CanvasReply | undefined>): Promise<void> {
    let reply: CanvasReply | undefined;
    let result: CommApplyResponse | undefined;
    try {
      reply = await request();
      result =
        reply && isRecord(reply.result) ? (reply.result as unknown as CommApplyResponse) : undefined;
      if (result) {
        this.dependencies.commit(result.protocol, result);
      }
      if (reply?.refresh) {
        await this.dependencies.refresh();
      }
    } finally {
      this.dependencies.answered(result);
    }
    if (reply) {
      await presentCanvasReply(reply);
    }
  }
}

/** The runtime target while it answers: the runtime a form is applied and tested at. */
async function liveRuntime(): Promise<CanvasLiveRuntime | undefined> {
  const runtime = await resolveRuntimeTarget();
  return runtime.status === "online_reachable" && runtime.endpoint
    ? { endpoint: runtime.endpoint, token: runtime.authToken }
    : undefined;
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return Boolean(value) && typeof value === "object" && !Array.isArray(value);
}
