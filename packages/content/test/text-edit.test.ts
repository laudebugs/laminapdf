import type { ContentTextRun, ObjectRef, Op, PageObject, TextEditReport } from "@laminapdf/sdk";
import { describe, expect, it } from "vitest";
import type { ContentRead } from "../src/host.ts";
import { TextEditor } from "../src/text-edit.ts";

/** An error as the engine throws one: its code, and a message that says more. */
function errorOf(code: string, message = code): Error {
  return Object.assign(new Error(message), { code });
}

/** The arguments of the first op of `step`. */
function argsOf(step: { ops: Op[] } | undefined): Record<string, unknown> {
  return ((step?.ops[0] ?? { args: {} }) as unknown as { args: Record<string, unknown> }).args;
}

interface Line {
  /** The text object that draws it; lines of one object touch, each its own show operator. Default: its own. */
  object?: number;
  text: string;
  box: [number, number, number, number];
  readOnly?: string;
}

/** A page of lines of text whose names change with every edit that touches it, as the engine's do. */
function world(lines: Line[] = []) {
  const page: Line[] =
    lines.length > 0
      ? lines
      : [
          { text: "Hello, world!", box: [72, 100, 200, 112] },
          { text: "A second line", box: [72, 130, 190, 142] },
        ];
  /** Bumped by an Undo: renames every object. */
  let version = 0;
  /** Bumped by an edit to an object: renames it, as the engine's content hash does. */
  const edited = new Map<number, number>();
  const objectOf = (line: Line, at: number) => line.object ?? at;
  const hashOf = (ordinal: number) => `v${version}.${edited.get(ordinal) ?? 0}`;
  /** Where a line's glyphs begin in its object. */
  const startOf = (at: number) => {
    const ordinal = objectOf(page[at] as Line, at);
    return page.slice(0, at).reduce((n, line, i) => (objectOf(line, i) === ordinal ? n + line.text.length : n), 0);
  };
  const steps: { label: string; ops: Op[] }[] = [];
  const runs = (): ContentTextRun[] =>
    page.map(
      (line, at) =>
        ({
          run: {
            object: { ordinal: objectOf(line, at), hash: hashOf(objectOf(line, at)) } as unknown as ObjectRef,
            start: startOf(at),
            end: startOf(at) + line.text.length,
          },
          text: line.text,
          bounds: line.box,
          fontName: "Helvetica",
          fontSize: 12,
          line: at,
          readOnly: line.readOnly,
        }) as unknown as ContentTextRun,
    );
  let editor: TextEditor;
  const report = (substitutions: object[]) =>
    ({
      fidelity: substitutions.length > 0 ? "substituted" : "exact",
      substitutions,
      grewBy: 0,
    }) as unknown as TextEditReport;
  /** One `editText` as the engine takes it: by the object's name, and over the glyphs of one show operator. */
  const editText = (args: { run: { object: ObjectRef; start: number; end: number }; text?: string }) => {
    const { ordinal, hash } = args.run.object;
    if (hash !== hashOf(ordinal)) throw errorOf("content-object-stale");
    const inside = page
      .map((line, at) => ({ line, at }))
      .filter(
        ({ line, at }) =>
          objectOf(line, at) === ordinal &&
          startOf(at) < args.run.end &&
          startOf(at) + line.text.length > args.run.start,
      );
    if (inside.length > 1) throw errorOf("invalid-op", "the run's glyphs aren't drawn by one show operator");
    const [hit] = inside;
    if (hit !== undefined) hit.line.text = args.text ?? "";
    edited.set(ordinal, (edited.get(ordinal) ?? 0) + 1);
  };
  const apply = async (ops: readonly Op[], label: string, pages: readonly number[]) => {
    for (const op of ops) {
      if (op.op === "editText") editText((op as unknown as { args: Parameters<typeof editText>[0] }).args);
    }
    steps.push({ label, ops: [...ops] });
    await editor.read(pages);
    return true;
  };
  let chain: Promise<unknown> = Promise.resolve();
  const said: string[] = [];
  const left: string[] = [];
  let objectsOf: () => PageObject[] = () => [];
  const focus = { count: 0 };
  /** Whether the fonts' fetches answer. */
  let online = true;
  /** How each read of the runs was asked for. */
  const reads: (ContentRead | undefined)[] = [];
  editor = new TextEditor({
    textRuns: async (_page, read) => {
      reads.push(read);
      return runs();
    },
    plan: async (_page, _run, text, fonts) => {
      if (text.includes("你")) throw errorOf("missing-glyph", "the font has no glyph for U+4F60");
      if (text.includes("č")) {
        if (fonts === undefined) throw errorOf("missing-glyph", "the font has no glyph for U+010D");
        return report([{ text: "č", font: "Times-Roman", kind: "substitute" }]);
      }
      return report([]);
    },
    chain: async (primary, text) => {
      if (!online) throw new TypeError("Failed to fetch");
      return { fonts: [primary, "times"], missing: [...text].filter((c) => c === "你") };
    },
    pageId: (p) => `p${p}`,
    apply,
    applyNow: apply,
    enqueue: <T>(work: () => Promise<T>) => {
      const run = chain.then(work);
      chain = run.catch(() => undefined);
      return run;
    },
    changed: () => undefined,
    clearOthers: () => undefined,
    focusPage: () => {
      focus.count += 1;
    },
    say: (message) => void said.push(message),
    objects: async () => objectsOf(),
    leaveTo: (where) => void left.push(where),
  });
  return {
    editor,
    page,
    steps,
    reads,
    said,
    focus,
    left,
    /** The history moves under the editor, as an Undo does: every run is renamed. */
    undo: () => {
      version += 1;
    },
    offline: (away: boolean) => {
      online = !away;
    },
    objects: (make: () => PageObject[]) => {
      objectsOf = make;
    },
  };
}

/** The first run on page 0, read. */
async function first(editor: TextEditor): Promise<ContentTextRun> {
  await editor.read([0]);
  return editor.on(0)[0] as ContentTextRun;
}

describe("a press on a page not read yet", () => {
  it("reads the page once, urgently, and picks the run under the press", async () => {
    const { editor, reads } = world();
    await editor.press(0, { x: 100, y: 106 }, false);
    expect(reads).toEqual([{ urgent: true }]);
    expect(editor.pick?.runs.map((r) => r.text)).toEqual(["Hello, world!"]);
  });
});

describe("typing into text the page shows", () => {
  it("makes one editText op when the line is finished, and the pick follows the renamed run", async () => {
    const { editor, steps, focus } = world();
    await editor.press(0, { x: 100, y: 106 }, false);
    expect(editor.typing?.original).toBe("Hello, world!");
    editor.typed("Hello, lamina!");
    expect(await editor.commit("enter")).toBe(true);
    expect(steps).toHaveLength(1);
    expect(steps[0]?.label).toBe("Edit text");
    const args = argsOf(steps[0]);
    expect(args).toMatchObject({ page: "p0", text: "Hello, lamina!" });
    expect(args).not.toHaveProperty("fonts");
    expect(editor.typing).toBeUndefined();
    expect(editor.pick?.runs.map((r) => r.text)).toEqual(["Hello, lamina!"]);
    expect(focus.count).toBeGreaterThan(0);
  });

  it("makes no op, and no step, when nothing changed or when Escape cancels", async () => {
    const { editor, steps } = world();
    await editor.press(0, { x: 100, y: 106 }, false);
    expect(await editor.commit("enter")).toBe(true);
    await editor.press(0, { x: 100, y: 106 }, false);
    editor.typed("Something else");
    editor.cancel();
    expect(steps).toHaveLength(0);
    expect(editor.typing).toBeUndefined();
  });

  it("puts the original back with Revert", async () => {
    const { editor } = world();
    await editor.press(0, { x: 100, y: 106 }, false);
    const before = editor.typing?.version ?? 0;
    editor.typed("Changed");
    editor.revert();
    expect(editor.typing?.text).toBe("Hello, world!");
    expect(editor.typing?.version).toBeGreaterThan(before);
  });

  it("deleting all the text of a line is an edit with empty text, named Delete text", async () => {
    const { editor, steps } = world();
    await editor.press(0, { x: 100, y: 106 }, false);
    editor.typed("");
    expect(await editor.commit("enter")).toBe(true);
    expect(steps[0]?.label).toBe("Delete text");
  });
});

// Issue #974.
describe("a font that doesn't load", () => {
  it("keeps the line open with its text and a plan that says why, and saves once the font arrives", async () => {
    const { editor, steps, offline } = world();
    offline(true);
    await editor.press(0, { x: 100, y: 106 }, false);
    editor.typed("č");
    expect(await editor.commit("enter")).toBe(false);
    expect(editor.typing).toMatchObject({ text: "č", plan: { kind: "unloaded" } });
    expect(steps).toHaveLength(0);

    offline(false);
    expect(await editor.commit("enter")).toBe(false); // the substitution is shown first
    expect(await editor.commit("enter")).toBe(true);
    expect(steps).toHaveLength(1);
  });

  it("lets a second Escape give the text up", async () => {
    const { editor, offline } = world();
    offline(true);
    await editor.press(0, { x: 100, y: 106 }, false);
    editor.typed("č");
    expect(await editor.escape()).toBe(false);
    expect(await editor.escape()).toBe(true);
    expect(editor.typing).toBeUndefined();
  });
});

describe("a substitution is shown before it is saved", () => {
  it("stays open on the first Enter with the notice, and saves the same text on the next with the fonts", async () => {
    const { editor, steps, said } = world();
    await editor.press(0, { x: 100, y: 106 }, false);
    editor.typed("Čech č");
    expect(await editor.commit("enter")).toBe(false);
    expect(editor.typing?.plan?.kind).toBe("substituted");
    expect(editor.typing?.shown).toBe("Čech č");
    expect(steps).toHaveLength(0);
    expect(await editor.commit("enter")).toBe(true);
    expect(steps).toHaveLength(1);
    expect(argsOf(steps[0]).fonts).toEqual(["helvetica", "times"]);
    expect(said[0]).toContain("č");
    expect(said[0]).toContain("Times-Roman");
  });

  it("is shown while typing, once the plan has run, so Enter saves at once", async () => {
    const { editor, steps } = world();
    await editor.press(0, { x: 100, y: 106 }, false);
    editor.typed("č");
    await editor.planNow();
    expect(editor.typing?.shown).toBe("č");
    expect(await editor.commit("enter")).toBe(true);
    expect(steps).toHaveLength(1);
  });

  it("is shown, not saved, when the person leaves the box before the plan has run", async () => {
    const { editor, steps } = world();
    await editor.press(0, { x: 100, y: 106 }, false);
    editor.typed("č");
    // No planNow: the click away comes within the delay.
    expect(await editor.commit("away")).toBe(false);
    expect(editor.typing?.shown).toBe("č");
    expect(steps).toHaveLength(0);
    expect(await editor.commit("away")).toBe(true);
    expect(steps).toHaveLength(1);
  });

  it("is one commit for a click away that is both a press and a blur, so the notice is seen before the text is saved", async () => {
    const { editor, steps } = world();
    await editor.press(0, { x: 100, y: 106 }, false);
    editor.typed("č");
    const press = editor.press(0, { x: 100, y: 136 }, false);
    const blur = editor.commit("away");
    expect(await blur).toBe(false);
    await press;
    expect(steps).toHaveLength(0);
    expect(editor.typing?.shown).toBe("č");
  });

  it("is saved, with its substitution told, when Edit mode is left before the notice was shown", async () => {
    const { editor, steps, said } = world();
    await editor.press(0, { x: 100, y: 106 }, false);
    editor.typed("č");
    expect(await editor.finish()).toBe(true);
    expect(steps).toHaveLength(1);
    expect(said.some((m) => m.includes("č"))).toBe(true);
  });

  it("is not saved at all for a character no font has, and says which", async () => {
    const { editor, steps } = world();
    await editor.press(0, { x: 100, y: 106 }, false);
    editor.typed("你好");
    expect(await editor.commit("away")).toBe(false);
    expect(editor.typing?.plan).toEqual({ kind: "missing", characters: ["你"] });
    expect(steps).toHaveLength(0);
  });
});

describe("text that can't be edited in place", () => {
  it("is picked and says why, but takes no typing", async () => {
    const { editor, steps } = world([{ text: "Chart label", box: [10, 10, 80, 22], readOnly: "type3-font" }]);
    await editor.press(0, { x: 20, y: 16 }, false);
    expect(editor.pick?.runs[0]?.readOnly).toBe("type3-font");
    expect(editor.typing).toBeUndefined();
    editor.editPicked();
    expect(editor.typing).toBeUndefined();
    expect(await editor.deleteText()).toBe(false);
    expect(steps).toHaveLength(0);
  });
});

describe("Delete on picked text", () => {
  it("removes the text of every picked line as one step named Delete text, last line first", async () => {
    const { editor, steps, page } = world();
    await editor.press(0, { x: 100, y: 106 }, false);
    await editor.press(0, { x: 100, y: 136 }, true);
    expect(editor.pick?.runs).toHaveLength(2);
    expect(await editor.deleteText()).toBe(true);
    expect(steps.map((s) => s.label)).toEqual(["Delete text", "Delete text"]);
    const texts = steps.map(
      (s) => (s.ops[0] as unknown as { args: { run: { object: ObjectRef } } }).args.run.object.ordinal,
    );
    expect(texts).toEqual([1, 0]);
    expect(page.map((l) => l.text)).toEqual(["", ""]);
    expect(editor.pick).toBeUndefined();
  });
});

describe("styling picked text", () => {
  it("is one setTextStyle op for all the picked lines, named for the change", async () => {
    const { editor, steps } = world();
    await editor.press(0, { x: 100, y: 106 }, false);
    // Editing began with the press: leaving it unchanged ends it with no op, then the style applies.
    expect(await editor.style({ bold: true })).toBe(true);
    expect(steps).toHaveLength(1);
    expect(steps[0]?.label).toBe("Bold text");
    expect(argsOf(steps[0])).toMatchObject({
      page: "p0",
      bold: true,
    });
    expect(editor.pick?.runs).toHaveLength(1);
  });

  it("saves the text being typed first, so the style is made on the edited run", async () => {
    const { editor, steps } = world();
    await editor.press(0, { x: 100, y: 106 }, false);
    editor.typed("Hello again");
    expect(await editor.style({ underline: true })).toBe(true);
    expect(steps.map((s) => s.label)).toEqual(["Edit text", "Underline text"]);
    expect(editor.pick?.runs[0]?.text).toBe("Hello again");
  });

  it("is not made while typed text can't be saved", async () => {
    const { editor, steps } = world();
    await editor.press(0, { x: 100, y: 106 }, false);
    editor.typed("你");
    expect(await editor.style({ bold: true })).toBe(false);
    expect(steps).toHaveLength(0);
  });
});

describe("stepping and announcing", () => {
  it("steps through editable lines and says which is picked", async () => {
    const { editor } = world();
    await first(editor);
    editor.cycle(0, 1);
    expect(editor.announcement()).toBe("Text “Hello, world!” selected, page 1, line 1");
    editor.cycle(0, 1);
    expect(editor.pick?.runs[0]?.text).toBe("A second line");
  });

  it("types into the first editable line inside a block's box, and Tab goes on to the next", async () => {
    const { editor, steps } = world();
    expect(await editor.editWithin(0, [0, 90, 300, 150])).toBe(true);
    expect(editor.typing?.original).toBe("Hello, world!");
    editor.typed("Hi");
    await editor.step(0, 1);
    expect(steps).toHaveLength(1);
    expect(editor.typing?.original).toBe("A second line");
    expect(await editor.editWithin(0, [400, 400, 500, 500])).toBe(false);
  });
});

describe("typed text is never lost or made on a stale name", () => {
  it("reads the line again when its turn comes, so an Undo between the click away and the edit is harmless", async () => {
    const { editor, steps, undo } = world();
    await editor.press(0, { x: 100, y: 106 }, false);
    editor.typed("Hello, lamina!");
    const saving = editor.commit("away");
    undo();
    expect(await saving).toBe(true);
    expect(steps).toHaveLength(1);
    expect(editor.pick?.runs[0]?.text).toBe("Hello, lamina!");
  });

  it("keeps the typed text, and says so, when the line itself changed under the box", async () => {
    const { editor, steps, page, said } = world();
    await editor.press(0, { x: 100, y: 106 }, false);
    editor.typed("Mine");
    const line = page[0];
    if (line) line.text = "Changed by an Undo";
    expect(await editor.commit("away")).toBe(false);
    expect(editor.typing?.text).toBe("Mine");
    expect(editor.typing?.original).toBe("Changed by an Undo");
    expect(said).toHaveLength(1);
    expect(steps).toHaveLength(0);
  });

  it("keeps the box open, with its text, when a press elsewhere meets text that can't be saved", async () => {
    const { editor, said } = world();
    await editor.press(0, { x: 100, y: 106 }, false);
    editor.typed("你好");
    await editor.press(0, { x: 100, y: 136 }, false);
    expect(editor.typing?.text).toBe("你好");
    expect(editor.typing?.original).toBe("Hello, world!");
    expect(said).toHaveLength(1);
  });

  it("doesn't drop a style change without a word when the first Enter is what the substitution waits for", async () => {
    const { editor, steps, said } = world();
    await editor.press(0, { x: 100, y: 106 }, false);
    editor.typed("č");
    expect(await editor.style({ bold: true })).toBe(false);
    expect(said).toHaveLength(1);
    expect(editor.typing?.text).toBe("č");
    expect(steps).toHaveLength(0);
    // Pressing it again, now that the notice was shown, saves the text and then styles it.
    expect(await editor.style({ bold: true })).toBe(true);
    expect(steps.map((s) => s.label)).toEqual(["Edit text", "Bold text"]);
  });

  it("Escape saves like Done, and a second Escape gives up text that can't be saved", async () => {
    const { editor, steps } = world();
    await editor.press(0, { x: 100, y: 106 }, false);
    editor.typed("Saved by Escape");
    expect(await editor.escape()).toBe(true);
    expect(steps).toHaveLength(1);
    await editor.press(0, { x: 100, y: 106 }, false);
    editor.typed("你");
    expect(await editor.escape()).toBe(false);
    expect(editor.typing?.escaped).toBe(true);
    expect(await editor.escape()).toBe(true);
    expect(editor.typing).toBeUndefined();
    expect(steps).toHaveLength(1);
  });
});

describe("Tab through the lines", () => {
  it("leaves to the inspector after the last line and to the page before the first", async () => {
    const { editor, left } = world();
    await editor.press(0, { x: 100, y: 136 }, false);
    await editor.step(0, 1);
    expect(left).toEqual(["inspector"]);
    expect(editor.typing).toBeUndefined();
    await editor.press(0, { x: 100, y: 106 }, false);
    await editor.step(0, -1);
    expect(left).toEqual(["inspector", "page"]);
  });
});

describe("a line drawn under deleted text", () => {
  it("is said to stay, since the core can't take off an underline it didn't draw", async () => {
    const { editor, said, objects } = world();
    objects(() => [{ kind: "path", bounds: [72, 111, 200, 113] }] as unknown as PageObject[]);
    await editor.press(0, { x: 100, y: 106 }, false);
    editor.cancel();
    expect(await editor.deleteText()).toBe(true);
    expect(said[0]).toContain("separate drawing");
  });
});

describe("Delete on runs that touch in one text object", () => {
  /** What a substitution leaves: "Č" and "ech" drawn by two show operators of one object. */
  const touching = (): Line[] => [
    { object: 0, text: "Č", box: [72, 100, 80, 112] },
    { object: 0, text: "ech", box: [80, 100, 100, 112] },
    { object: 1, text: "Other", box: [72, 130, 110, 142] },
  ];

  it("deletes the leftovers of a substitution, one op for each run", async () => {
    const { editor, steps, page } = world(touching());
    await editor.press(0, { x: 75, y: 106 }, false);
    await editor.press(0, { x: 90, y: 106 }, true);
    expect(editor.pick?.runs).toHaveLength(2);
    expect(await editor.deleteText()).toBe(true);
    expect(steps).toHaveLength(2);
    expect(page.map((l) => l.text)).toEqual(["", "", "Other"]);
  });

  it("deletes two touching runs picked with Shift, and leaves a run that was not picked", async () => {
    const { editor, page } = world(touching());
    await editor.press(0, { x: 90, y: 106 }, false);
    await editor.press(0, { x: 75, y: 106 }, true);
    expect(await editor.deleteText()).toBe(true);
    expect(page.map((l) => l.text)).toEqual(["", "", "Other"]);
  });

  it("deletes non-touching runs of one object, each from the page as the one before left it", async () => {
    const { editor, page } = world([
      { object: 0, text: "one", box: [72, 100, 100, 112] },
      { object: 0, text: "two", box: [200, 100, 230, 112] },
    ]);
    await editor.press(0, { x: 80, y: 106 }, false);
    await editor.press(0, { x: 210, y: 106 }, true);
    expect(await editor.deleteText()).toBe(true);
    expect(page.map((l) => l.text)).toEqual(["", ""]);
  });

  it("reads the page first, so a Delete right after an Undo names the runs as they are now", async () => {
    const { editor, page, undo } = world();
    await editor.press(0, { x: 100, y: 106 }, false);
    await editor.press(0, { x: 100, y: 136 }, true);
    undo();
    expect(await editor.deleteText()).toBe(true);
    expect(page.map((l) => l.text)).toEqual(["", ""]);
  });
});
