import { describe, expect, it } from "vitest";
import shared from "../../../../fixtures/security/forbidden.json" with { type: "json" };
import ops from "../../../../fixtures/security/op-permissions.json" with { type: "json" };
import { forbiddenOf, type GatedPermissions, needsFor, refusedTool } from "./forbidden.js";

/** The cases the desktop engine reads too. */
const { cases } = shared as {
  cases: { openedWith: "user" | "owner"; permissions: GatedPermissions; forbidden: string[] }[];
};

describe("what a file's permissions forbid", () => {
  it.each(cases.map((c) => [JSON.stringify(c.permissions), c.openedWith, c] as const))(
    "%s, opened with the %s password",
    (_permissions, _opened, c) => {
      expect(forbiddenOf(c.permissions, c.openedWith)).toEqual(c.forbidden);
    },
  );
});

describe("the bit each op needs", () => {
  it("is the shared table's for every op it lists, and edit for the rest", () => {
    for (const tool of ["comment", "fill", "organise"] as const) {
      for (const op of ops[tool]) expect([op, needsFor(op)]).toEqual([op, tool]);
    }
    for (const op of ops.none) expect([op, needsFor(op)]).toEqual([op, null]);
    for (const c of ops.cases) expect([c.op, needsFor(c.op)]).toEqual([c.op, c.needs]);
  });

  it("refuses the first op a file forbids, and none the permissions password lifted", () => {
    expect(refusedTool(["comment", "edit"], ["edit"])).toBe("edit");
    expect(refusedTool([null, "organise"], ["comment"])).toBeUndefined();
  });
});
