// Editing a password-protected file in the document worker, in Chromium, Firefox and WebKit: the
// worker keeps the passwords while the document is open, so its edits are drawn from copies the
// render backend opens with them, a protect's edits are drawn under the passwords it set, the
// permissions password lifts the file's limits, and a signature names itself for a notice.

import { Document, init, type Op } from "@laminapdf/sdk";
import {
  authenticateOwner,
  createViewer,
  documentSecurity,
  signatureNames,
  type ViewerClient,
} from "@laminapdf/viewer";
import { afterEach, beforeAll, describe, expect, it } from "vitest";
import listed from "../../../../fixtures/encrypted/passwords.json" with { type: "json" };
import written from "../../../../fixtures/encrypted/written/expected.json" with { type: "json" };
import { hook, next, read, rejection, testViewer } from "./helpers.js";

/** The fixtures' passwords, read from their sidecars: no password is written in a test. */
const OPEN = written.files["r6-user.pdf"].password;
const OWNER = written.owner_password;
const USER = listed.files["r4-aes-128-user.pdf"].user;

let rpc: ViewerClient | undefined;

beforeAll(async () => {
  await init();
});

/** A file opened without a password whose limits forbid comments and content changes. */
const LIMITED = "fixtures/encrypted/written/r6-owner-permissions.pdf";

/** An edit of each kind its limits forbid. */
const REFUSED: Record<string, (client: ViewerClient) => Op[]> = {
  edit: () => [{ op: "setMetadata", args: { patch: { title: "Changed" } } } as Op],
  comment: (client) => [
    {
      op: "addAnnot",
      args: {
        page: client.document?.pages[0]?.id,
        spec: { type: "shape", kind: "square", rect: { x0: 20, y0: 20, x1: 60, y1: 50 }, border: { width: 2 } },
      },
    } as Op,
  ],
};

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
    const client = await opened("fixtures/encrypted/written/r6-user.pdf", OPEN);
    const edited = await client.applyEdit(rotateFirst(client), { label: "Rotate" });
    const width = await drawn(client);
    expect([edited.history.steps.length, edited.pages[0]?.rotation, width > 0]).toEqual([1, 90, true]);
  });

  it("draws the edits after a protect under the passwords it set, and saves the file protected", async () => {
    const client = await opened("fixtures/golden/examples/hello.pdf");
    const protect = { op: "setEncryption", args: { user: USER, owner: OWNER } } as Op;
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
    const client = await opened("fixtures/encrypted/written/r6-user.pdf", OPEN);
    await authenticateOwner(client, OWNER);
    const protect = { op: "setEncryption", args: { user: USER, owner: `other-${OWNER}` } } as Op;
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
    const first = { op: "setEncryption", args: { user: USER } } as Op;
    const second = { op: "setEncryption", args: { user: OPEN, owner: OWNER } } as Op;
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
    expect(() => Document.open(copy.bytes, { password: OPEN })).toThrow();
    using saved = Document.open(copy.bytes, { password: USER });
    expect(saved.encryptionInfo()?.openedWith).toBe("user");
  });

  it("says what the protect waiting for the save sets, without its passwords", async () => {
    const client = await opened("fixtures/golden/examples/hello.pdf");
    const protect = {
      op: "setEncryption",
      args: { user: "", owner: OWNER, permissions: { print: "none", copy: false } },
    } as Op;
    await client.applyEdit([protect], { label: "Protect" });
    const security = await documentSecurity(client);
    expect(security.pendingProtection).toEqual({
      requireOpen: false,
      limit: true,
      permissions: { print: "none", copy: false, fillForms: true, comment: true, assemble: true },
      encryptMetadata: true,
    });
    expect(JSON.stringify(security)).not.toContain(OWNER);
  });

  it("keeps a protect the depth limit dropped when a later protect is undone", async () => {
    const client = await opened("fixtures/golden/examples/hello.pdf");
    await client.applyEdit([{ op: "setEncryption", args: { user: USER } } as Op], { label: "P1" });
    // 500 more steps push P1 off the bottom of the history: it can't be undone any more.
    for (let i = 0; i < 500; i++) {
      await client.applyEdit([{ op: "setMetadata", args: { patch: { title: `T${i}` } } } as Op], { label: `E${i}` });
    }
    await client.applyEdit([{ op: "setEncryption", args: { user: OPEN } } as Op], { label: "P2" });
    await client.undoEdit();
    const copy = await client.copyEdits({ mode: "auto" });
    using saved = Document.open(copy.bytes, { password: USER });
    expect([(await documentSecurity(client)).pending, saved.encryptionInfo()?.openedWith]).toEqual(["set", "user"]);
  }, 120_000);

  it.each(Object.entries(REFUSED))(
    "refuses %s on a file whose limits forbid it, until the permissions password",
    async (_tool, ops) => {
      const client = await opened(LIMITED);
      const allowed = (await documentSecurity(client)).forbidden;
      const refused = await rejection(client.applyEdit(ops(client), { label: "Refused" }));
      const copy = await rejection(client.copyWithEdit(ops(client), {}));
      await authenticateOwner(client, OWNER);
      const edited = await client.applyEdit(ops(client), { label: "Lifted" });
      expect([
        allowed,
        (refused as { code?: string }).code,
        (copy as { code?: string }).code,
        edited.history.steps.length,
      ]).toEqual([["comment", "edit"], "edit-forbidden", "edit-forbidden", 1]);
    },
  );

  it("refuses a sign that makes a new field where the limits allow only filling in", async () => {
    rpc = await testViewer("pdfium");
    const source = Document.open(await read("fixtures/golden/examples/hello.pdf"));
    source.setEncryption({ user: "", owner: OWNER, permissions: { comment: false, assemble: false } });
    const bytes = source.save();
    source.free();
    await rpc.open(bytes);
    const page = rpc.document?.pages[0]?.id;
    const sign = {
      op: "sign",
      args: {
        target: { kind: "newField", page, rect: { x0: 0, y0: 0, x1: 100, y1: 40 }, name: "Sig" },
        params: { signingTime: "D:20261130120000Z" },
      },
    } as unknown as Op;
    const refused = await rejection(rpc.applyEdit([sign], { label: "Sign" }));
    expect([(await documentSecurity(rpc)).forbidden, (refused as { code?: string }).code]).toEqual([
      ["comment", "edit", "organise"],
      "edit-forbidden",
    ]);
  });

  it("refuses a protect mixed with other ops: a change of protection is a step of its own", async () => {
    const client = await opened("fixtures/golden/examples/hello.pdf");
    const mixed = [
      { op: "setMetadata", args: { patch: { title: "T" } } } as Op,
      { op: "setEncryption", args: { user: USER } } as Op,
    ];
    const refused = await rejection(client.applyEdit(mixed, { label: "Mixed" }));
    expect([(refused as { code?: string }).code, (await documentSecurity(client)).pending]).toEqual([
      "invalid-op",
      undefined,
    ]);
  });

  it("loses the edits the permissions password allowed when the worker restarts, and binds the limits again", async () => {
    const client = await opened(LIMITED);
    const view = createViewer({ client });
    const host = document.createElement("div");
    Object.assign(host.style, { width: "600px", height: "400px", position: "fixed", top: "0", left: "0" });
    document.body.append(host);
    view.mount(host);
    view.open(client.document as NonNullable<ViewerClient["document"]>);
    view.edits.permit((await authenticateOwner(client, OWNER)).forbidden);
    await view.edits.apply([{ op: "setMetadata", args: { patch: { title: "Changed" } } } as Op], "Title");
    const restarted = next(client, "restarted");
    void hook(client, "__crash").catch(() => undefined);
    const after = await restarted;
    const state = view.edits.getState();
    expect([after.edits, state.history.steps.length, state.forbidden]).toEqual(["lost", 0, ["comment", "edit"]]);
    view.destroy();
    host.remove();
  });

  it("takes the edits a file's limits allow: its pages turn", async () => {
    const client = await opened(LIMITED);
    const edited = await client.applyEdit(rotateFirst(client), { label: "Rotate" });
    expect(edited.history.steps.length).toBe(1);
  });

  it("lifts the limits once the permissions password is given, and refuses a wrong one", async () => {
    const client = await opened("fixtures/encrypted/written/r6-owner-permissions.pdf");
    const before = await documentSecurity(client);
    const wrong = await rejection(authenticateOwner(client, OPEN));
    const after = await authenticateOwner(client, OWNER);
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
