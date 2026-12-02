import { useSyncExternalStore } from "react";
import { afterEach, describe, expect, it } from "vitest";
import { page, userEvent } from "vitest/browser";
import written from "../../../../fixtures/encrypted/written/expected.json" with { type: "json" };
import {
  ProtectDialog,
  ProtectFlow,
  type ProtectHost,
  type ProtectionNow,
  RemoveProtectionDialog,
} from "../../src/editing.ts";
import { cleanup, renderIn, settled } from "./render.tsx";

/** The fixtures' passwords, read from their sidecars: no password is written in a test. */
const OPEN = written.files["r6-user.pdf"].password;
const OWNER = written.owner_password;

afterEach(cleanup);

/** The fixture passwords, which the dialogs take and must show nowhere but in their own fields. */

/** A host whose file is protected as `now` says, and that records what a protect was given. */
function host(now: ProtectionNow): ProtectHost & { readonly given: unknown[] } {
  const given: unknown[] = [];
  return {
    given,
    security: async () => now,
    signatures: async () => [{ kind: "approval", signer: "Amara Okafor", field: "Chair", date: "29 Oct 2026" }],
    claimsPdfa: async () => false,
    protect: async (options) => {
      given.push(options);
      return true;
    },
    protectCopy: async () => true,
    authenticate: async (password) => {
      if (password !== OWNER) throw Object.assign(new Error("wrong-password"), { code: "wrong-password" });
    },
    remove: async () => undefined,
  };
}

const UNPROTECTED: ProtectionNow = { info: undefined, needsPassword: false, pending: undefined };

const RESTRICTED: ProtectionNow = {
  info: {
    handler: "Standard",
    version: 5,
    revision: 6,
    keyBits: 256,
    stringCipher: "aes-256",
    streamCipher: "aes-256",
    encryptMetadata: true,
    permissions: {
      print: true,
      printHighQuality: false,
      modify: false,
      copy: false,
      annotate: true,
      fillForms: true,
      accessibility: true,
      assemble: false,
    },
    permissionBits: 0,
    openedWith: "user",
  },
  needsPassword: true,
  pending: undefined,
};

/** Both dialogs over `flow`, redrawn as it changes. */
function Connected({ flow }: { readonly flow: ProtectFlow }) {
  const state = useSyncExternalStore(flow.subscribe.bind(flow), () => flow.getState());
  const { dialog } = state;
  return (
    <>
      <ProtectDialog
        state={dialog.phase === "protect" ? dialog : undefined}
        onChoose={(next) => flow.choose(next)}
        onProtect={(passwords, copy) => void flow.protect(passwords, copy)}
        onClose={() => flow.close()}
      />
      <RemoveProtectionDialog
        state={dialog.phase === "remove" ? dialog : undefined}
        onRemove={(password) => void flow.remove(password)}
        onChange={(password) => void flow.change(password)}
        onPermit={(password) => void flow.permit(password)}
        onClose={() => flow.close()}
      />
    </>
  );
}

/** The page's markup and the text it shows: attributes and words, never an input's value. */
const shown = () => document.documentElement.outerHTML;

describe("the Protect dialog", () => {
  it("names the signature it removes, says when the passwords differ, and keeps them in their fields", async () => {
    const fake = host(UNPROTECTED);
    const flow = new ProtectFlow(fake);
    renderIn(<Connected flow={flow} />);
    await flow.openProtect();
    await settled();
    const dialog = page.getByRole("dialog", { name: "Protect document" });
    await expect.element(dialog.getByRole("note")).toBeVisible();
    const note = dialog.getByRole("note").element().textContent ?? "";
    expect([...note].filter((c) => c.charCodeAt(0) > 126).map((c) => c.charCodeAt(0))).toEqual([]);
    expect(note).toContain("this signature no longer applies: Amara Okafor (Chair), signed on 29 Oct 2026.");
    await expect.element(dialog.getByLabelText("Open password", { exact: true })).toHaveFocus();
    await dialog.getByLabelText("Open password", { exact: true }).fill(OPEN);
    await dialog.getByLabelText("Type it again", { exact: true }).fill("open");
    // Still being typed (shorter than the first): no mismatch yet; leaving the field shows it, as an alert.
    expect(dialog.getByText("The passwords don’t match.").query()).toBe(null);
    await userEvent.tab();
    await expect.element(dialog.getByRole("alert")).toHaveTextContent("The passwords don’t match.");
    // Show reveals the field's own text, as a pressed toggle; nothing else shows it.
    const show = dialog.getByRole("button", { name: "Show the open password" });
    await show.click();
    await expect.element(show).toHaveAttribute("aria-pressed", "true");
    expect((dialog.getByLabelText("Open password", { exact: true }).element() as HTMLInputElement).type).toBe("text");
    expect(shown()).not.toContain(OPEN);
    await dialog.getByLabelText("Type it again", { exact: true }).fill(OPEN);
    await dialog.getByRole("button", { name: "Remove signature and protect" }).click();
    await expect.poll(() => fake.given.length).toBe(1);
    expect(fake.given[0]).toMatchObject({ user: OPEN, owner: "" });
    // Closed, the fields are emptied: nothing typed stays behind.
    await expect.poll(() => document.querySelector('[role="dialog"]')).toBe(null);
    for (const input of document.querySelectorAll("input")) expect(input.value).not.toContain(OPEN);
    expect(shown()).not.toContain(OPEN);
  });

  it("says what is wrong as an alert and puts the focus in the first field to fix", async () => {
    const flow = new ProtectFlow(host(UNPROTECTED));
    renderIn(<Connected flow={flow} />);
    await flow.openProtect();
    await settled();
    const dialog = page.getByRole("dialog", { name: "Protect document" });
    await dialog.getByLabelText("Type it again", { exact: true }).click();
    await dialog.getByRole("button", { name: "Remove signature and protect" }).click();
    await expect.element(dialog.getByLabelText("Open password", { exact: true })).toHaveFocus();
    await expect
      .element(dialog.getByRole("alert"))
      .toHaveTextContent("Type a password to open the file, or untick Require a password to open.");
  });

  it("keeps Fill in forms and sign ticked while Add comments is, and says why", async () => {
    const flow = new ProtectFlow(host(UNPROTECTED));
    renderIn(<Connected flow={flow} />);
    await flow.openProtect();
    await settled();
    const dialog = page.getByRole("dialog", { name: "Protect document" });
    await dialog.getByText("Limit printing, copying and editing", { exact: true }).click();
    const fill = dialog.getByRole("checkbox", { name: "Fill in forms and sign" });
    await expect.element(fill).toBeDisabled();
    await expect.element(fill).toBeChecked();
    await expect.element(dialog.getByText("Adding comments lets people fill in forms too.")).toBeVisible();
    await dialog.getByText("Add comments", { exact: true }).click();
    await expect.element(fill).toBeEnabled();
    await dialog.getByText("Fill in forms and sign", { exact: true }).click();
    expect(flow.getState().dialog).toMatchObject({ choices: { comment: false, fillForms: false } });
  });

  it("says the limits are requests and that screen readers always read the text", async () => {
    const flow = new ProtectFlow(host(UNPROTECTED));
    renderIn(<Connected flow={flow} />);
    await flow.openProtect();
    await settled();
    const dialog = page.getByRole("dialog", { name: "Protect document" });
    await dialog.getByText("Limit printing, copying and editing", { exact: true }).click();
    await expect.element(dialog.getByText(/Screen readers can always read the text/)).toBeVisible();
    await expect.element(dialog.getByRole("group", { name: "Allowed" })).toBeVisible();
  });
});

describe("the Remove protection dialog", () => {
  it("summarises the protection, asks for the permissions password and says when it doesn't match", async () => {
    const flow = new ProtectFlow(host(RESTRICTED));
    renderIn(<Connected flow={flow} />);
    await flow.openRemove();
    await settled();
    const dialog = page.getByRole("dialog", { name: "Remove protection" });
    await expect
      .element(
        dialog.getByText("Printing low resolution only · no copying · no changes to the content · no page changes"),
      )
      .toBeVisible();
    const field = dialog.getByLabelText("Permissions password", { exact: true });
    await expect.element(field).toHaveFocus();
    await field.fill(OPEN);
    await dialog.getByRole("button", { name: "Remove protection" }).click();
    await expect
      .element(dialog.getByRole("alert"))
      .toHaveTextContent("That password doesn’t match. Check with whoever protected the file.");
    await expect.element(field).toHaveAttribute("aria-invalid", "true");
    expect(shown()).not.toContain(OPEN);
  });

  it("says a file that opens without a password but sets limits needs the permissions password", async () => {
    const flow = new ProtectFlow(host({ ...RESTRICTED, needsPassword: false }));
    renderIn(<Connected flow={flow} />);
    await flow.openRemove();
    await settled();
    const dialog = page.getByRole("dialog", { name: "Remove protection" });
    await expect
      .element(dialog)
      .toHaveAccessibleDescription(
        "This file opens without a password but sets limits. To remove protection, enter the permissions password.",
      );
  });

  it("is Change protection, not Remove protection, when Protect is asked for on a limited file", async () => {
    const flow = new ProtectFlow(host(RESTRICTED));
    renderIn(<Connected flow={flow} />);
    await flow.openProtect();
    await settled();
    const dialog = page.getByRole("dialog", { name: "Change protection" });
    await expect.element(dialog.getByRole("button", { name: "Remove protection" })).not.toBeInTheDocument();
    await dialog.getByLabelText("Permissions password", { exact: true }).fill(OWNER);
    await dialog.getByRole("button", { name: "Change passwords or limits…" }).click();
    await expect.element(page.getByRole("dialog", { name: "Change protection" })).toBeVisible();
    await expect.poll(() => flow.getState().dialog.phase).toBe("protect");
  });
});
