// The window's unsaved mark: told to the main process once per change, never on a notification
// that changes nothing.

import { describe, expect, it, vi } from "vitest";
import { type UnsavedSource, unsavedTeller } from "./editing.tsx";

/** A window whose shown document's history is `steps` step ids at `position`, and how many are unsaved. */
function fakeWindow() {
  const state = { steps: [] as number[], position: 0, unsaved: 0 };
  const invoke = vi.fn(() => Promise.resolve(undefined));
  const source = {
    client: {
      get unsaved() {
        return state.unsaved > 0;
      },
      get unsavedDocs() {
        return state.unsaved > 0 ? [4] : [];
      },
    },
    viewer: {
      edits: {
        getState: () => ({
          history: { steps: state.steps.map((id) => ({ id })), position: state.position, unsaved: state.unsaved },
        }),
      },
    },
    shell: { invoke },
  } as unknown as UnsavedSource;
  /** A new edit: a step after those done, unsaved. */
  const edit = () => {
    const id = (state.steps.at(-1) ?? 0) + 1;
    state.steps = [...state.steps.slice(0, state.position), id];
    state.position = state.steps.length;
    state.unsaved += 1;
  };
  return { source, state, invoke, edit };
}

describe("the unsaved mark", () => {
  it("is told once for each change, and not for a notification that changes nothing", () => {
    const { source, invoke, edit } = fakeWindow();
    const tell = unsavedTeller(source);
    tell();
    tell();
    edit();
    tell();
    tell();
    expect(invoke.mock.calls).toEqual([
      ["set_unsaved", { unsaved: false, docs: [] }],
      ["set_unsaved", { unsaved: true, docs: [4] }],
    ]);
  });

  it("is told again for a new edit while it stays set, so a quit's earlier answer is asked again", () => {
    const { source, state, invoke, edit } = fakeWindow();
    const tell = unsavedTeller(source);
    edit();
    tell();
    // Undone, then a new edit in its place: the mark stays set, but the edit is new.
    state.position = 0;
    edit();
    state.unsaved = 1;
    tell();
    expect(invoke).toHaveBeenCalledTimes(2);
  });
});
