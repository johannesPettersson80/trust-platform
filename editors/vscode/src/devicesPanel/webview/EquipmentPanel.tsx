// The connections of a piece of equipment on an HMI page (specification 39 §21.3): each terminal of
// the equipment and the variable at a device's channel that it uses. The HMI Builder's own service
// reads and writes them; what is applied joins the page's unsaved edit.

import React from "react";
import { Boxes, X } from "lucide-react";

import type { EquipmentDetails } from "../../hmiBuilder/editor/equipmentDetails";
import { hardwareWords } from "../../hmiBuilder/editor/hardwareStatus";
import type { Bridge } from "./bridge";
import { Badge } from "./look";

export interface Equipment {
    instance: string;
    details?: EquipmentDetails;
    error?: string;
    /** What came of each `Apply`, by its number. */
    applied?: { round: number; error?: string };
}

/** The equipment after a message of the host about it. */
export function equipmentAfter(
    before: Equipment | undefined,
    message: Omit<Equipment, "applied"> & { applied?: { error?: string } },
): Equipment {
    const kept: Equipment = before?.instance === message.instance ? before : { instance: message.instance };
    if (message.applied !== undefined) {
        const round = (kept.applied?.round ?? 0) + 1;
        return { ...kept, applied: { round, error: message.applied.error } };
    }
    return message.details === undefined && message.error === undefined
        ? kept
        : { ...kept, details: message.details, error: message.error };
}

/** The last word of a path such as `Main.Pump`. */
export function equipmentName(instance: string): string {
    return instance.split(".").pop() ?? instance;
}

export function EquipmentPanel({
    equipment,
    bridge,
    onClose,
}: {
    equipment: Equipment;
    bridge: Bridge;
    onClose: () => void;
}) {
    const { details, applied } = equipment;
    /** What the user chose and did not apply yet. */
    const [chosen, setChosen] = React.useState<Record<string, string>>({});
    const [busy, setBusy] = React.useState(false);
    React.useEffect(() => {
        setBusy(false);
        if (applied !== undefined && applied.error === undefined) {
            setChosen({});
        }
    }, [applied]);
    const name = equipmentName(equipment.instance);
    return (
        <>
            <header className="side-head">
                <Badge look={{ icon: Boxes, hue: "computer" }} size="l" />
                <div className="card-text">
                    <h2 title={equipment.instance}>{name}</h2>
                    <span className="card-sub">Equipment on an HMI page</span>
                </div>
                <button type="button" className="quiet-icon" aria-label="Close" title="Close" onClick={onClose}>
                    <X size={16} aria-hidden="true" />
                </button>
            </header>
            <div className="side-body">
                <p className="purpose" role="status">
                    {details === undefined
                        ? (equipment.error ?? "Reading the connections…")
                        : hardwareWords(details.hardware)}
                </p>
                {details !== undefined && !details.owned && (
                    <p className="hint">Your PLC code declares this equipment: connect it there.</p>
                )}
                {(details?.terminals ?? []).map((terminal) => {
                    const id = `terminal-${terminal.member}`;
                    const value = chosen[terminal.member] ?? terminal.value ?? "";
                    return (
                        <div key={terminal.member} className="field">
                            <span className="field-name">
                                <label htmlFor={id}>{terminal.title}</label>
                                {!terminal.required && <span className="required">Optional</span>}
                            </span>
                            <select
                                id={id}
                                className="input"
                                value={value}
                                disabled={busy || details?.owned !== true}
                                aria-invalid={terminal.error !== undefined && terminal.error !== ""}
                                onChange={({ target }) =>
                                    setChosen((before) => ({ ...before, [terminal.member]: target.value }))
                                }
                            >
                                <option value="">{`Choose ${terminal.direction}…`}</option>
                                {value !== "" && !terminal.choices.some((choice) => choice.path === value) && (
                                    <option value={value}>{value} (not in the project)</option>
                                )}
                                {terminal.choices.map((choice) => (
                                    <option key={choice.path} value={choice.path}>
                                        {choice.path}
                                        {choice.address ? ` · ${choice.address}` : ""}
                                    </option>
                                ))}
                            </select>
                            {terminal.error ? <span className="field-error">{terminal.error}</span> : null}
                            {terminal.help ? <span className="field-help">{terminal.help}</span> : null}
                        </div>
                    );
                })}
                {applied?.error !== undefined && (
                    <p className="field-error" role="alert">
                        {applied.error}
                    </p>
                )}
                <div className="form-foot">
                    <div className="form-buttons">
                        {details?.owned === true && (
                            <button
                                type="button"
                                className="button primary"
                                disabled={busy || Object.keys(chosen).length === 0}
                                onClick={() => {
                                    setBusy(true);
                                    bridge.equipment({ verb: "apply", revision: details.revision, signals: chosen });
                                }}
                            >
                                {busy ? "Applying…" : "Apply"}
                            </button>
                        )}
                        <button
                            type="button"
                            className="button"
                            disabled={busy}
                            onClick={() => bridge.equipment({ verb: "refresh" })}
                        >
                            Read again
                        </button>
                        <button type="button" className="button" onClick={() => bridge.equipment({ verb: "return" })}>
                            Back to the HMI page
                        </button>
                    </div>
                </div>
            </div>
        </>
    );
}
