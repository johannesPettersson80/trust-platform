// What belongs to the project and to no runtime (specification 25 §5.9): its libraries, its build,
// its equipment, and the runtimes that it lists.

import React from "react";
import { FolderCog, X } from "lucide-react";

export function ProjectPanel({
  name,
  onClose,
  children,
}: {
  name: string;
  onClose: () => void;
  children: React.ReactNode;
}) {
  return (
    <>
      <header className="side-head">
        <span className="badge badge-l hue-computer" aria-hidden="true">
          <FolderCog size={24} strokeWidth={1.8} />
        </span>
        <div className="card-text">
          <h2 title={name}>{name}</h2>
          <span className="card-sub">Project settings</span>
        </div>
        <button type="button" className="quiet-icon" aria-label="Close" title="Close" onClick={onClose}>
          <X size={16} aria-hidden="true" />
        </button>
      </header>
      <div className="side-body">{children}</div>
    </>
  );
}
