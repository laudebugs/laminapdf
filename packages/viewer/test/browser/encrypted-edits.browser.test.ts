// Editing a password-protected file in the document worker, in Chromium, Firefox and WebKit: the
// worker keeps the passwords while the document is open, so its edits are drawn from copies the
// render backend opens with them, a protect's edits are drawn under the passwords it set, the
// permissions password lifts the file's limits, and a signature names itself for a notice.

import type { Op } from "@laminapdf/sdk";
import { authenticateOwner, documentSecurity, signatureNames, type ViewerClient } from "@laminapdf/viewer";
import { afterEach, describe, expect, it } from "vitest";
import { read, rejection, testViewer } from "./helpers.js";

let rpc: ViewerClient | undefined;

afterEach(() => {
  rpc?.terminate();
  rpc = undefined;
});

/** The fixture `path` opened in a new viewer, with `password` when it needs one. */
async function opened(path: string, password?: string): Promise<ViewerClient> {
  rpc = await testViewer("pdfium");
  await rpc.open(await read(path), password === undefined ? {} : { password });
  return rpc;
}

/** Turns the first page a quarter turn: an edit that redraws it. */
function rotateFirst(client: ViewerClient): Op[] {
  const id = client.document?.pages[0]?.id ?? "";
  return [{ op: "rotatePage", args: { page: id, rotate: 90 } } as Op];
}

/** Draws the first page; resolves its width. */
async function drawn(client: ViewerClient): Promise<number> {
  const bitmap = await client.render({ page: 0, scale: 0.25 });
  const width = bitmap.width;
  bitmap.bitmap.close();
  return width;
}

describe("edits to an encrypted file", () => {
  it("takes an edit to a file opened with its open password and draws it", async () => {
    const client = await opened("fixtures/encrypted/written/r6-user.pdf", "open-pw");
    const edited = await client.applyEdit(rotateFirst(client), { label: "Rotate" });
    const width = await drawn(client);
    expect([edited.history.steps.length, edited.pages[0]?.rotation, width > 0]).toEqual([1, 90, true]);
  });

  it("draws the edits after a protect under the passwords it set, and saves the file protected", async () => {
    const client = await opened("fixtures/golden/examples/hello.pdf");
    const protect = { op: "setEncryption", args: { user: "user-pw", owner: "owner-pw" } } as Op;
    await client.applyEdit([protect], { label: "Protect" });
    await client.applyEdit(rotateFirst(client), { label: "Rotate" });
    const width = await drawn(client);
    const copy = await client.copyEdits({ mode: "auto" });
    await client.adoptEdits(copy.token);
    const security = await documentSecurity(client);
    expect([width > 0, security.info?.openedWith, security.needsPassword, security.pending]).toEqual([
      true,
      "owner",
      true,
      undefined,
    ]);
    await client.applyEdit(rotateFirst(client), { label: "Rotate again" });
    expect(await drawn(client)).toBeGreaterThan(0);
  });

  it("opens the copy that lays out text from a file it protected, with the rights of whoever protected it", async () => {
    const client = await opened("fixtures/encrypted/written/r6-user.pdf", "open-pw");
    await authenticateOwner(client, "owner-pw");
    const protect = { op: "setEncryption", args: { user: "user-pw", owner: "other-owner-pw" } } as Op;
    await client.applyEdit([protect], { label: "Protect" });
    const copy = await client.copyEdits({ mode: "auto" });
    await client.adoptEdits(copy.token);
    await client.editInTextCopy({ text: true });
    await client.applyEdit(rotateFirst(client), { label: "Rotate" });
    const security = await documentSecurity(client);
    expect([security.info?.openedWith, security.forbidden, (await drawn(client)) > 0]).toEqual(["owner", [], true]);
  });

  it("makes a protect a step of its own, which undo takes back and redo makes again", async () => {
    const client = await opened("fixtures/golden/examples/hello.pdf");
    const first = { op: "setEncryption", args: { user: "user-pw" } } as Op;
    const second = { op: "setEncryption", args: { user: "open-pw", owner: "owner-pw" } } as Op;
    const protect = await client.applyEdit([first], { label: "Protect" });
    await client.applyEdit([second], { label: "Protect again" });
    const seen = [(await documentSecurity(client)).pending];
    await client.undoEdit();
    seen.push((await documentSecurity(client)).pending);
    await client.undoEdit();
    seen.push((await documentSecurity(client)).pending);
    await client.redoEdit();
    seen.push((await documentSecurity(client)).pending);
    expect([protect.history.steps.map((s) => s.label), seen]).toEqual([["Protect"], ["set", "set", undefined, "set"]]);
    // The step undone and made again is the first protect: its password opens the saved file.
    await client.undoEdit();
    await client.redoEdit();
    const copy = await client.copyEdits({ mode: "auto" });
    await client.adoptEdits(copy.token);
    expect((await documentSecurity(client)).needsPassword).toBe(true);
  });

  it("lifts the limits once the permissions password is given, and refuses a wrong one", async () => {
    const client = await opened("fixtures/encrypted/written/r6-owner-permissions.pdf");
    const before = await documentSecurity(client);
    const wrong = await rejection(authenticateOwner(client, "open-pw"));
    const after = await authenticateOwner(client, "owner-pw");
    expect([before.forbidden, (wrong as { code?: string }).code, after.forbidden, after.info?.openedWith]).toEqual([
      ["comment", "edit"],
      "wrong-password",
      [],
      "owner",
    ]);
    await client.applyEdit([{ op: "removeEncryption", args: {} } as Op], { label: "Remove protection" });
    expect((await documentSecurity(client)).pending).toBe("remove");
  });

  it("names a signature by its field and what it says of itself", async () => {
    const client = await opened("fixtures/signed/approval.pdf");
    const plan = await client.planSave({ mode: "fullRewrite", invalidateSignatures: true });
    const fields = plan.signatures.flatMap((s) => (s.field === undefined ? [] : [s.field]));
    const names = await signatureNames(client, fields);
    expect(names.length).toBe(1);
    expect(names[0]?.field).toBe(fields[0]);
    expect(names[0]?.fieldName ?? names[0]?.signer).toBeTruthy();
  });
});
