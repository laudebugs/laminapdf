import { describe, expect, it } from "vitest";
import shared from "../../../fixtures/security/password-input-attributes.json" with { type: "json" };
import { PASSWORD_INPUT_ATTRIBUTES } from "../src/security/password-attributes.ts";

describe("the password fields' attributes", () => {
  it("are the shared set, as the DOM names them", () => {
    const { autoComplete, ...data } = PASSWORD_INPUT_ATTRIBUTES;
    expect({ autocomplete: autoComplete, ...data }).toEqual(shared.attributes);
  });
});
