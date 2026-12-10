// The Comment toolbar's groups: the markup button names the markup tool used last and its menu
// holds all four, Draw ▾ holds Ink and the shapes, More ▾ holds Attach file, and the comment
// stepper runs Previous comment and Next comment and says which comment is selected.

import { afterEach, describe, expect, it, vi } from "vitest";
import { userEvent } from "vitest/browser";
import type { CommandId } from "../../src/commands/types.ts";
import { CommentToolbar, type CommentToolbarProps } from "../../src/editing.ts";
import { WithCommands } from "../commands.tsx";
import { FakeEdits } from "../fakes.ts";
import { cleanup, renderIn } from "./render.tsx";

afterEach(cleanup);

const IDS: CommandId[] = [
  "comment.select",
  "comment.highlight",
  "comment.underline",
  "comment.strike",
  "comment.caret",
  "comment.note",
  "comment.text-box",
  "comment.ink",
  "comment.shape",
  "comment.attach-file",
  "comments.previous",
  "comments.next",
];

/** The toolbar under Comment mode's commands, each handled by `run` with its id and arguments. */
function Toolbar({ run, ...props }: Partial<CommentToolbarProps> & { run: (id: CommandId, args?: unknown) => void }) {
  const actions = Object.fromEntries(IDS.map((id) => [id, (args: unknown) => run(id, args)]));
  return (
    <WithCommands edits={new FakeEdits()} comment actions={actions}>
      <CommentToolbar
        tool="select"
        shape="rectangle"
        text="textBox"
        colours={[]}
        colour={undefined}
        onColour={() => {}}
        width={undefined}
        onWidth={() => {}}
        count={0}
        hint=""
        {...props}
      />
    </WithCommands>
  );
}

const button = (name: string) =>
  [...document.querySelectorAll("button")].find(
    (b) => b.getAttribute("aria-label") === name || b.textContent === name,
  ) as HTMLButtonElement;

/** Opens the menu of the button named `menu` and chooses its item `item`. */
async function choose(menu: string, item: string): Promise<void> {
  await userEvent.click(button(menu));
  const found = () =>
    [...document.querySelectorAll<HTMLElement>("[role^=menuitem]")].find((i) => i.textContent?.trim() === item);
  await expect.poll(found).toBeDefined();
  await userEvent.click(found() as HTMLElement);
}

describe("CommentToolbar's groups", () => {
  it("names the markup tool used last, and its menu turns on any of the four", async () => {
    const run = vi.fn();
    renderIn(<Toolbar run={run} markup="underline" />);
    expect(document.querySelector('[data-tool="underline"]')?.textContent).toContain("Underline");
    expect(document.querySelector('[data-tool="highlight"]')).toBeNull();
    await choose("Choose a markup tool", "Caret");
    expect(run).toHaveBeenCalledWith("comment.caret", undefined);
  });

  it("says when the markup menu opens and closes, closing only after the chosen tool ran", async () => {
    const heard: string[] = [];
    renderIn(<Toolbar run={(id) => heard.push(id)} onMarkupMenu={(open) => heard.push(open ? "opened" : "closed")} />);
    await choose("Choose a markup tool", "Underline");
    await expect.poll(() => heard).toEqual(["opened", "comment.underline", "closed"]);
  });

  it("holds Ink and the shapes in Draw, and Attach file in More", async () => {
    const run = vi.fn();
    renderIn(<Toolbar run={run} />);
    await choose("Draw", "Ink");
    await choose("Draw", "Ellipse");
    await choose("More tools", "Attach file");
    expect(run.mock.calls.map(([id, args]) => [id, args ?? null])).toEqual([
      ["comment.ink", null],
      ["comment.shape", "ellipse"],
      ["comment.attach-file", null],
    ]);
  });

  it("names Draw's tool while one is on", () => {
    renderIn(<Toolbar run={() => {}} tool="shape" shape="arrow" />);
    expect(button("Draw: Arrow")).toBeDefined();
  });
});

describe("CommentToolbar's comment stepper", () => {
  it("runs Previous comment and Next comment, and says which comment is selected", async () => {
    const run = vi.fn();
    renderIn(<Toolbar run={run} place={{ number: 2, total: 4 }} />);
    expect(document.querySelector(".paper-stepper-place")?.textContent).toBe("Comment 2 of 4");
    await userEvent.click(button("Next comment"));
    await userEvent.click(button("Previous comment"));
    expect(run.mock.calls.map(([id]) => id)).toEqual(["comments.next", "comments.previous"]);
  });

  it("names no place before it has moved", () => {
    renderIn(<Toolbar run={() => {}} />);
    expect(document.querySelector(".paper-stepper-place")).toBeNull();
  });
});
