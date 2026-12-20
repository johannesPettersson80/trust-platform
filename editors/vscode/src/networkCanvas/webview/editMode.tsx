import { createContext, useContext } from "react";
import type { AddSlotRequest } from "./types";

// Only Edit draws slots. The selected cell names its exact destination (§5.14).
export interface EditModeValue {
  editMode: boolean;
  onPickSlot: (slot: AddSlotRequest) => void;
}

export const EditModeContext = createContext<EditModeValue>({
  editMode: false,
  onPickSlot: () => {},
});

export function useEditMode(): EditModeValue {
  return useContext(EditModeContext);
}
