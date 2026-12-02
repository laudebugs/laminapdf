import { describe, expect, it } from "vitest";
import shared from "../../../../fixtures/security/forbidden.json" with { type: "json" };
import { forbiddenOf, type GatedPermissions } from "./forbidden.js";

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
