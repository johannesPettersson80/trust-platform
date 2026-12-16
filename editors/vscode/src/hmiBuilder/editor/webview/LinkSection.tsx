// The inspector's Link section (specification 39, §11.2 item 6): the runtime address, the link made from it with
// Copy link, and the link's QR code with Save QR code. The language server makes the link and the code, and says
// whether there is a link at all (`trust-lsp.hmiPageLink`, §17.3 item 5); this only shows them.

import { useEffect } from "react";

import type { HmiObjectModel } from "../../drawing/model";
import { RUST_RULES } from "../messages";
import { Field } from "./Field";
import { useRust, useRustAnswer } from "./rust";
import type { LinkContext } from "./useLink";

/** What `trust-lsp.hmiPageLink` answers: what the link is to, none when there is nothing to make a link to. */
interface LinkAnswer {
    subject: { kind: "page" | "equipment"; name: string } | null;
    /** The runtime's address as the link holds it; none when none was typed or the one typed is refused. */
    address?: string | null;
    link?: string | null;
    qr?: string | null;
    fileName?: string | null;
    problem?: string | null;
}

interface LinkSectionProps {
    link: LinkContext;
    /** The object whose equipment the link goes to; without one, the page being edited. */
    object?: HmiObjectModel;
}

export function LinkSection({ link, object }: LinkSectionProps) {
    const { call } = useRust();
    /** The question to the language server for an address: this page's link, or this object's. */
    const question = (address: string): unknown =>
        object ? { action: "equipment", object, address } : { action: "page", file: link.file, address };
    const answer = useRustAnswer<LinkAnswer>(
        call,
        [object ?? link.file, link.address],
        (ask) => ask<LinkAnswer>(RUST_RULES.pageLink, question(link.address)),
        // Typing an address keeps the section on screen while the language server answers.
        true,
    );
    /** An address was typed: the workspace remembers it once the language server accepts it. */
    const typed = (address: string): void => {
        link.onAddress(address);
        call<LinkAnswer>(RUST_RULES.pageLink, question(address)).then(
            (made) => {
                // The address as the link holds it, or none for a blank one. A refused address comes back with a
                // reason and no address, and is not remembered, so no credential is kept.
                if (made.address || !made.problem) link.onRemember(made.address ?? "");
            },
            () => undefined,
        );
    };
    return answer?.subject ? (
        <LinkBody link={link} answer={answer} subject={answer.subject.kind} onType={typed} />
    ) : null;
}

interface LinkBodyProps {
    link: LinkContext;
    answer: LinkAnswer;
    subject: "page" | "equipment";
    onType: (address: string) => void;
}

function LinkBody({ link, answer, subject, onType }: LinkBodyProps) {
    const { file, address, onAsk, onCopy, onSave } = link;
    // Without an address, the host looks for the selected run target's web server again.
    useEffect(() => {
        if (!address) onAsk();
        // Only a section shown anew asks; the answer changes the address, which asks nothing.
        // eslint-disable-next-line react-hooks/exhaustive-deps
    }, [file]);
    const { link: text, qr, fileName, problem } = answer;
    return (
        <section className="hb-section" data-part="link">
            <h2>Link</h2>
            <Field name="link-address" label="Runtime address" value={address} onCommit={onType} />
            {problem ? (
                <p className="hb-error" data-part="link-problem">
                    {problem}
                </p>
            ) : null}
            {!text && !problem ? (
                <p className="hb-hint" data-part="link-hint">
                    Type the address a phone or a panel reaches this runtime at.
                </p>
            ) : null}
            {text && qr && fileName ? (
                <>
                    <Field
                        name="link"
                        label={subject === "page" ? "Page link" : "Equipment link"}
                        value={text}
                        readOnly
                    />
                    <div className="hb-row">
                        <button
                            type="button"
                            className="hb-secondary"
                            data-action="copy-link"
                            onClick={() => onCopy(text)}
                        >
                            Copy link
                        </button>
                        <button
                            type="button"
                            className="hb-secondary"
                            data-action="save-qr"
                            onClick={() => onSave(qr, fileName)}
                        >
                            Save QR code
                        </button>
                    </div>
                    <img
                        className="hb-qr"
                        data-part="qr"
                        alt={`QR code of ${text}`}
                        src={`data:image/svg+xml;utf8,${encodeURIComponent(qr)}`}
                    />
                </>
            ) : null}
        </section>
    );
}
