import { describe, expect, it } from "vitest";
import { readerCommandsFor } from "./commands.tsx";
import { FakeEdits } from "./fakes.ts";

const noop = () => undefined;

describe("Form design's commands", () => {
  const actions = Object.fromEntries(
    [
      "form-design.add-date-field",
      "form-design.add-text-field",
      "form-design.add-signature-field",
      "form-design.toggle-snap",
    ].map((id) => [id, noop]),
  );
  const { registry, context } = readerCommandsFor({ design: true, edits: new FakeEdits(), actions });

  it("refuse the date tool, naming why, wherever it is run from", () => {
    const availability = registry.availability("form-design.add-date-field", context);
    expect(availability.state).toBe("disabled");
    expect(availability.state === "disabled" ? availability.reason : "").toContain("format settings");
  });

  it("allow the other field tools once the mode is on", () => {
    expect(registry.availability("form-design.add-text-field", context).state).toBe("available");
    expect(registry.availability("form-design.add-signature-field", context).state).toBe("available");
  });

  it("are not offered for a tool nothing handles, and are for one something does", () => {
    expect(registry.availability("form-design.add-list-box", context).state).not.toBe("available");
    expect(registry.availability("form-design.toggle-snap", context).state).toBe("available");
  });
});
