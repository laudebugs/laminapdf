import { describe, expect, it } from "vitest";
import { readerCommandsFor } from "./commands.tsx";
import { FakeEdits } from "./fakes.ts";

const noop = () => undefined;

describe("Redact mode's commands", () => {
  const handled = (ids: readonly string[]) => Object.fromEntries(ids.map((id) => [id, noop]));

  it("are left out until the app gives them handlers, and run once it does", () => {
    const { registry, context } = readerCommandsFor({ redact: true, edits: new FakeEdits() });
    expect(registry.availability("redact.open", context).state).toBe("hidden");
    const given = readerCommandsFor({
      redact: true,
      edits: new FakeEdits(),
      actions: handled(["redact.open", "redact.mark-text"]),
    });
    expect(given.registry.availability("redact.open", given.context).state).toBe("available");
    expect(given.registry.availability("redact.mark-text", given.context).state).toBe("available");
  });

  it("refuse marking where the file's permissions forbid comments, but still preview and finish", () => {
    const edits = new FakeEdits([], 0, { forbidden: ["comment"] });
    const { registry, context } = readerCommandsFor({
      redact: true,
      edits,
      actions: handled(["redact.mark-area", "redact.preview", "redact.done"]),
    });
    const marking = registry.availability("redact.mark-area", context);
    expect(marking.state).toBe("disabled");
    expect(marking.state === "disabled" ? marking.reason : "").toContain("comments");
    expect(registry.availability("redact.preview", context).state).toBe("available");
    expect(registry.availability("redact.done", context).state).toBe("available");
  });

  it("say on a phone why Redact isn't there", () => {
    const { registry, context } = readerCommandsFor({
      redact: true,
      edits: new FakeEdits(),
      actions: handled(["redact.on-larger-screen"]),
    });
    const phone = registry.availability("redact.on-larger-screen", context);
    expect(phone.state).toBe("disabled");
    expect(registry.get("redact.on-larger-screen")?.title).toBe("Redact on a larger screen");
    expect(registry.availability("redact.open", context).state).toBe("hidden");
  });

  it("have no single-key shortcut: redaction is deliberate", () => {
    const { registry } = readerCommandsFor({ redact: true, edits: new FakeEdits() });
    for (const id of ["redact.open", "redact.mark-text", "redact.mark-area", "redact.mark-selection"] as const) {
      expect(registry.get(id)?.shortcuts ?? []).toEqual([]);
    }
  });
});
