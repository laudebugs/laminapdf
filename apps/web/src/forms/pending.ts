// The answers a form refused (Paper P02) are not part of the document, so saving or closing asks about
// them first. Fill & Sign's controller registers the question for its viewer; saving and the close
// guard ask it without knowing anything of forms. No package value is imported.

/** What the question is for: a save (or a copy), or closing the file. */
export type EntryPurpose = "save" | "close";

/** Asks about the refused answers; resolves whether to go on without them (true when there are none). */
type EntryGate = (purpose: EntryPurpose) => Promise<boolean>;

const gates = new WeakMap<object, EntryGate>();

/** Registers `gate` for `viewer` (or removes it); returns the function that removes it. */
export function setEntryGate(viewer: object, gate: EntryGate | undefined): () => void {
  if (gate === undefined) gates.delete(viewer);
  else gates.set(viewer, gate);
  return () => {
    if (gates.get(viewer) === gate) gates.delete(viewer);
  };
}

/** Whether `viewer`'s file may be saved or closed now: false when the person went to a refused answer instead. */
export function confirmEntries(viewer: object, purpose: EntryPurpose): Promise<boolean> {
  return gates.get(viewer)?.(purpose) ?? Promise.resolve(true);
}
