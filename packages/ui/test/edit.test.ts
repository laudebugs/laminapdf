import { describe, expect, it } from "vitest";
import { editCommands } from "../src/commands/edit-commands.ts";
import { readerCommands } from "../src/commands/reader-commands.ts";
import { CommandRegistry } from "../src/commands/registry.ts";
import { shortcutProblems } from "../src/commands/shortcuts.ts";
import type { CommandContext } from "../src/commands/types.ts";
import { editsSummary } from "../src/content/edits-summary.ts";
import { keyShortcuts } from "../src/edit/edit-area.tsx";
import { inSentence, saveStateText, sessionStarted } from "../src/edit/edit-controls.ts";
import { revertedText } from "../src/edit/outcome.ts";
import { laterMessage } from "../src/later-messages.ts";
import { FakeEdits, fakePlatform } from "./fakes.ts";

function registry(): CommandRegistry {
  const commands = new CommandRegistry();
  for (const command of editCommands()) commands.register(command);
  return commands;
}

const context = (edits?: FakeEdits, actions: CommandContext["actions"] = {}): CommandContext => ({
  platform: fakePlatform(),
  ...(edits === undefined ? {} : { edits }),
  actions,
});

describe("the edit session's words", () => {
  it("say how many changes are unsaved", () => {
    const texts = [0, 1, 4].map((n) => saveStateText(new FakeEdits(["a", "b", "c", "d"], n).getState()));
    expect(texts).toEqual(["No unsaved changes", "1 unsaved change", "4 unsaved changes"]);
  });

  it("put a step's label in a sentence, keeping a name's capitals", () => {
    expect([inSentence("Rotate page 5"), inSentence("PDF/A metadata")]).toEqual(["rotate page 5", "PDF/A metadata"]);
  });

  it("say what an undo did, and what it left alone", () => {
    const step = { id: 1, label: "Rotate page 5", pages: [4], at: 0 };
    expect([
      revertedText({ step, way: "undo", outcome: "applied" }),
      revertedText({ step, way: "redo", outcome: "applied" }),
      revertedText({ step, way: "undo", outcome: "partial" }),
      revertedText({ step, way: "undo", outcome: "skipped" }),
    ]).toEqual([
      "Undid “Rotate page 5”",
      "Redid “Rotate page 5”",
      "Undid part of “Rotate page 5”: a later change replaced the rest, so it stays",
      "Couldn't undo “Rotate page 5”: later changes replaced all of it, so it's gone from the history",
    ]);
  });

  it("start a session at the first edit", () => {
    expect([sessionStarted(new FakeEdits().getState()), sessionStarted(new FakeEdits(["a"], 0).getState())]).toEqual([
      false,
      true,
    ]);
  });
});

describe("the edit commands", () => {
  it("each have a visible home besides the palette", () => {
    expect(editCommands().filter((c) => c.home.length === 0)).toEqual([]);
  });

  it("bind Undo to Mod+Z and Redo to Shift+Mod+Z and Ctrl+Y, without colliding with the reader's", () => {
    const keys = Object.fromEntries(
      editCommands().map((c) => [c.id, (c.shortcuts ?? []).map((b) => [b.mac, b.other, b.on ?? "both"])]),
    );
    expect([keys["edit.undo"], keys["edit.redo"]]).toEqual([
      [["Mod+Z", "Mod+Z", "both"]],
      [
        ["Mod+Shift+Z", "Mod+Y", "both"],
        ["Mod+Shift+Z", "Mod+Shift+Z", "other"],
      ],
    ]);
    const all = [...readerCommands(), ...editCommands()];
    expect([...shortcutProblems(all, "web"), ...shortcutProblems(all, "desktop")]).toEqual([]);
  });

  it("name the step Undo and Redo would take", () => {
    const commands = registry();
    const ctx = context(new FakeEdits(["Rotate page 5", "Rotate page 2"], 1));
    const title = (id: "edit.undo" | "edit.redo") => commands.title(commands.get(id) as never, ctx);
    expect([title("edit.undo"), title("edit.redo")]).toEqual(["Undo rotate page 5", "Redo rotate page 2"]);
  });

  it("disable Undo with nothing done and Redo with nothing undone", () => {
    const commands = registry();
    const ctx = context(new FakeEdits(["a"], 1));
    expect([commands.availability("edit.undo", ctx).state, commands.availability("edit.redo", ctx)]).toEqual([
      "available",
      { state: "disabled", reason: "There is nothing to redo." },
    ]);
  });

  it("keep Undo and Redo on while a call runs, since the step it leaves isn't known yet", () => {
    const commands = registry();
    const ctx = context(new FakeEdits(["a"], 1, { busy: true }));
    expect(commands.availability("edit.redo", ctx).state).toBe("available");
  });

  it("disable turning pages when the file's permissions forbid page changes, saying why", () => {
    const commands = registry();
    const ctx = context(new FakeEdits(["a"], 1, { forbidden: ["organise"] }), {
      "pages.rotate-right": () => undefined,
    });
    expect(commands.availability("pages.rotate-right", ctx)).toEqual({
      state: "disabled",
      reason: laterMessage("edit.forbidden.organise"),
    });
    const free = context(new FakeEdits(["a"], 1, { forbidden: ["comment"] }), {
      "pages.rotate-right": () => undefined,
    });
    expect(commands.availability("pages.rotate-right", free).state).toBe("available");
  });

  it("undo, redo and go to a step through the session", async () => {
    const commands = registry();
    const edits = new FakeEdits(["a", "b", "c"], 3);
    const ctx = context(edits);
    await commands.run("edit.undo", ctx);
    await commands.run("edit.redo", ctx);
    await commands.run("edit.go-to-step", ctx, { args: 0 });
    expect(edits.went).toEqual([2, 3, 0]);
  });

  it("read a step number for Go to step, from 0 to the steps kept", () => {
    const args = editCommands().find((c) => c.id === "edit.go-to-step")?.args;
    const ctx = context(new FakeEdits(["a", "b"], 2));
    expect([args?.parse("1", ctx), args?.parse("3", ctx)]).toEqual([
      { ok: true, value: 1, summary: "Step 1" },
      { ok: false, error: "There is no step 3. Enter a step from 0 (the file as opened) to 2." },
    ]);
  });

  it("leave Show history and the page turns to the shell, out of view without its handlers", () => {
    const commands = registry();
    const ctx = context(new FakeEdits());
    expect(commands.availability("edit.history", ctx).state).toBe("hidden");
  });

  it("list every binding of Redo in its aria-keyshortcuts, once each", () => {
    const redo = editCommands().find((c) => c.id === "edit.redo")?.shortcuts ?? [];
    const ctx = context(new FakeEdits());
    expect([keyShortcuts(redo, ctx, "mac"), keyShortcuts(redo, ctx, "other")]).toEqual([
      "Meta+Shift+Z",
      "Control+Y Control+Shift+Z",
    ]);
  });
});

describe("the Edit row's edits summary", () => {
  const step = (id: number, pages: number[]) => ({ id, label: `Step ${id}`, pages, at: 0 });
  const slice = (pages: number[][], position = pages.length, dropped = 0) => ({
    history: { steps: pages.map((p, i) => step(i, p)), position, dropped, unsaved: position },
    busy: false,
    blocked: undefined,
    notice: undefined,
  });
  const text = (...args: Parameters<typeof slice>) => editsSummary(slice(...args)).text;

  it("says there are no edits yet, with nothing to review", () => {
    expect(editsSummary(slice([]))).toEqual({ text: "No edits yet", reviewable: false });
  });

  it("names the page when every edit is on it", () => {
    expect(text([[8]])).toBe("1 edit on page 9");
    expect(text([[8], [8]])).toBe("2 edits on page 9");
  });

  it("names the last edit's page when the edits are spread over pages", () => {
    expect(text([[2], [8], [8]])).toBe("3 edits, the last on page 9");
  });

  it("names the last page an edit over several pages touched", () => {
    expect(text([[1, 2]])).toBe("1 edit on page 3");
    expect(text([[1], [1, 2]])).toBe("2 edits, the last on page 3");
  });

  it("counts only the steps done, and those the depth limit dropped", () => {
    expect(text([[2], [8]], 1)).toBe("1 edit on page 3");
    expect(text([[8]], 1, 4)).toBe("5 edits, the last on page 9");
  });

  it("leaves the page out when the last edit touched none", () => {
    expect(text([[], []])).toBe("2 edits");
  });

  it("says every edit is undone, and keeps them to review", () => {
    expect(editsSummary(slice([[8], [8]], 0))).toEqual({ text: "All edits undone", reviewable: true });
  });
});
