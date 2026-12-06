// The top bar's edit area with its session's tool toggles (the Link tool, O12), from the tool
// registry the edit runtime's pointer handling shares. Loaded with later.ts once a document is open.

import type { EditControls, KeyPlatform } from "@laminapdf/ui";
import { toolsOf, EditArea as UiEditArea } from "@laminapdf/ui/editing";
import type { ReactNode } from "react";

/** The top bar's edit area, with the tool toggles of its session. */
export function EditArea({ edits, keys }: { edits: EditControls; keys: KeyPlatform }): ReactNode {
  return <UiEditArea edits={edits} keys={keys} tools={toolsOf(edits)} />;
}
