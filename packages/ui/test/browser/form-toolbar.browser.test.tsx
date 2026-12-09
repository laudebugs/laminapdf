// Fill & Sign's toolbar: the field stepper says where the focus is in the form's tab order, moves
// with Previous field and Next field, and says so, disabled, on a file without fields; Sign is a
// menu whose item opens Add a signature image.

import { afterEach, describe, expect, it, vi } from "vitest";
import { userEvent } from "vitest/browser";
import type { CommandId } from "../../src/commands/types.ts";
import { FormToolbar, type FormToolbarProps } from "../../src/editing.ts";
import { WithCommands } from "../commands.tsx";
import { FakeEdits } from "../fakes.ts";
import { cleanup, renderIn } from "./render.tsx";

afterEach(cleanup);

/** The toolbar under Fill & Sign's commands, each handled by `run` with its id. */
function Toolbar({ run, ...props }: Partial<FormToolbarProps> & { run: (id: CommandId) => void }) {
  const ids: CommandId[] = ["form.focus-next-field", "form.focus-previous-field", "sign.add-signature-image"];
  const actions = Object.fromEntries(ids.map((id) => [id, () => run(id)]));
  return (
    <WithCommands edits={new FakeEdits()} form actions={actions}>
      <FormToolbar highlight={false} required={undefined} {...props} />
    </WithCommands>
  );
}

const button = (name: string) =>
  [...document.querySelectorAll("button")].find((b) => b.getAttribute("aria-label") === name || b.textContent === name);
const place = () => document.querySelector(".paper-stepper-place")?.textContent;

describe("FormToolbar's field stepper", () => {
  it("names the focused field's place and steps with Previous field and Next field", async () => {
    const run = vi.fn();
    renderIn(<Toolbar run={run} place={{ number: 3, total: 12 }} />);
    expect(place()).toBe("Field 3 of 12");
    await userEvent.click(button("Next field") as HTMLButtonElement);
    await userEvent.click(button("Previous field") as HTMLButtonElement);
    expect(run.mock.calls).toEqual([["form.focus-next-field"], ["form.focus-previous-field"]]);
  });

  it("counts the fields while none is focused", () => {
    renderIn(<Toolbar run={() => {}} place={{ number: undefined, total: 12 }} />);
    expect(place()).toBe("12 fields");
  });

  it("says a file has no form fields, with both buttons disabled", () => {
    renderIn(<Toolbar run={() => {}} hasFields={false} place={{ number: undefined, total: 0 }} />);
    expect(place()).toBe("No form fields");
    expect((button("Next field") as HTMLButtonElement).disabled).toBe(true);
    expect((button("Previous field") as HTMLButtonElement).disabled).toBe(true);
    // Each says why it is off.
    const describedBy = button("Next field")?.getAttribute("aria-describedby") ?? "";
    expect(document.getElementById(describedBy)?.textContent).toBe("No form fields");
  });
});

describe("FormToolbar's Sign menu", () => {
  it("opens Add a signature image from its item", async () => {
    const run = vi.fn();
    renderIn(<Toolbar run={run} />);
    await userEvent.click(button("Sign") as HTMLButtonElement);
    const item = () =>
      [...document.querySelectorAll<HTMLElement>("[role=menuitem]")].find((i) =>
        i.textContent?.startsWith("Add a signature image"),
      );
    await expect.poll(item).toBeDefined();
    await userEvent.click(item() as HTMLElement);
    expect(run).toHaveBeenCalledWith("sign.add-signature-image");
  });
});
