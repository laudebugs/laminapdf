import { describe, expect, it } from "vitest";
import shared from "../../../../fixtures/security/password-input-attributes.json" with { type: "json" };
import { PASSWORD_FIELD_ATTRIBUTES } from "./password-attributes.js";

describe("a PDF form's password field", () => {
  it("carries the shared attributes that keep password managers away", () => {
    expect(PASSWORD_FIELD_ATTRIBUTES).toEqual(shared.attributes);
  });
});
