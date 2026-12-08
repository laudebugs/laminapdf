// How often the commands' views draw again as the edit session changes (round E19): a button
// draws when what it shows changed, and every button shares one subscription to the session.

import { Profiler } from "react";
import { flushSync } from "react-dom";
import { afterEach, describe, expect, it } from "vitest";
import { useCommand } from "../../src/commands/react.tsx";
import type { CommandId } from "../../src/commands/types.ts";
import { CommandsProvider } from "../../src/index.ts";
import { readerCommandsFor } from "../commands.tsx";
import { FakeEdits, FakeViewer } from "../fakes.ts";
import { cleanup, renderIn } from "./render.tsx";

afterEach(cleanup);

/** A button showing command `id`'s title and whether it can run. */
function CommandButton({ id }: { id: CommandId }) {
  const command = useCommand(id);
  return (
    <button type="button" disabled={command.availability.state !== "available"}>
      {command.title}
    </button>
  );
}

/** The edit session's FakeEdits, counting its listeners. */
class CountedEdits extends FakeEdits {
  listening = 0;

  override subscribe(listener: () => void): () => void {
    this.listening += 1;
    const stop = super.subscribe(listener);
    return () => {
      this.listening -= 1;
      stop();
    };
  }
}

/** `buttons` Undo and Redo buttons over `edits`, and how many times they have drawn. */
function buttonsOver(edits: CountedEdits, buttons: number) {
  const { registry, context } = readerCommandsFor({ viewer: new FakeViewer(), edits });
  const draws = { count: 0 };
  const ids: CommandId[] = Array.from({ length: buttons }, (_, i) => (i % 2 === 0 ? "edit.undo" : "edit.redo"));
  renderIn(
    <CommandsProvider registry={registry} context={context} keys="other" listen={false}>
      <Profiler
        id="buttons"
        onRender={() => {
          draws.count += 1;
        }}
      >
        {ids.map((id, i) => (
          // biome-ignore lint/suspicious/noArrayIndexKey: the buttons never move
          <CommandButton key={i} id={id} />
        ))}
      </Profiler>
    </CommandsProvider>,
  );
  return draws;
}

describe("the commands' views as the edit session changes", () => {
  it("share one subscription to the session, however many buttons there are", () => {
    const edits = new CountedEdits(["Rotate page 1"]);
    buttonsOver(edits, 40);
    expect(edits.listening).toBe(1);
  });

  it("draw nothing again for a change no button shows", () => {
    const edits = new CountedEdits(["Rotate page 1"]);
    const draws = buttonsOver(edits, 10);
    const before = draws.count;
    flushSync(() => edits.set({ notice: undefined, history: { ...edits.getState().history, dropped: 0 } }));
    expect(draws.count).toBe(before);
  });

  it("draw once for an edit that renames Undo", () => {
    const edits = new CountedEdits(["Rotate page 1"]);
    const draws = buttonsOver(edits, 10);
    const before = draws.count;
    const history = edits.getState().history;
    const step = { id: 2, label: "Delete page 3", pages: [2], at: 0 };
    flushSync(() => edits.set({ history: { ...history, steps: [...history.steps, step], position: 2 } }));
    expect(draws.count - before).toBe(1);
  });
});
