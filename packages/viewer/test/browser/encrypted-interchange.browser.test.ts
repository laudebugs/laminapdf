// What the worker makes from a password-protected file, in Chromium, Firefox and WebKit: the
// comment summary, a comments export and a form data import read the open document with the
// passwords it holds.

import { Builder, Document, init, type Op } from "@laminapdf/sdk";
import { authenticateOwner, documentSecurity, type ViewerClient } from "@laminapdf/viewer";
import { afterEach, beforeAll, describe, expect, it } from "vitest";
import listed from "../../../../fixtures/encrypted/passwords.json" with { type: "json" };
import written from "../../../../fixtures/encrypted/written/expected.json" with { type: "json" };
import { read, testViewer } from "./helpers.js";

/** The fixtures' passwords, read from their sidecars: no password is written in a test. */
const OWNER = written.owner_password;
const USER = listed.files["r4-aes-128-user.pdf"].user;

let rpc: ViewerClient | undefined;
let font: Uint8Array;

beforeAll(async () => {
  await init({ extract: true });
  font = await read("fixtures/fonts/NotoSans-Regular.ttf");
});

afterEach(() => {
  rpc?.terminate();
  rpc = undefined;
});

/** A one-page form that needs `USER` to open and forbids copying until `OWNER` is given. */
function lockedForm(): Uint8Array {
  const builder = new Builder({ id: new TextEncoder().encode("lamina-locked-fm"), producer: "lamina tests" });
  // A page with no text, so no font keeps the summary from drawing it.
  builder.page([612, 792]).finish();
  using doc = builder.finish();
  const page = doc.pages[0]?.id ?? "";
  doc.apply([
    {
      op: "createField",
      args: {
        name: "name",
        kind: { type: "text" },
        widgets: [{ page, rect: { x0: 140, y0: 100, x1: 300, y1: 120 } }],
        value: { type: "text", value: "Ada" },
      },
    },
  ]);
  doc.setEncryption({ user: USER, owner: OWNER, permissions: { copy: false } });
  return doc.save();
}

/** The locked form opened in a new viewer with its open password, with one comment added. */
async function openedWithComment(): Promise<ViewerClient> {
  rpc = await testViewer("pdfium");
  await rpc.open(lockedForm(), { password: USER });
  const note = {
    op: "addAnnot",
    args: {
      page: rpc.document?.pages[0]?.id,
      spec: { type: "shape", kind: "square", rect: { x0: 20, y0: 20, x1: 60, y1: 50 } },
      common: { contents: "Check this" },
    },
  } as unknown as Op;
  await rpc.applyEdit([note], { label: "Comment" });
  return rpc;
}

/** The summary of the open document: whether it is protected, and the reason of each warning. */
async function summarised(client: ViewerClient) {
  const made = await client.commentSummary({ fonts: [font.slice()] });
  using summary = Document.open(made.bytes);
  return { encrypted: summary.isEncrypted, reasons: made.warnings.map((w) => w.data?.reason) };
}

describe("a password-protected file", () => {
  it("is summarised, its pages listed without drawings until the permissions password allows copying", async () => {
    const client = await openedWithComment();
    const before = await summarised(client);
    await authenticateOwner(client, OWNER);
    const after = await summarised(client);
    expect([before, after]).toEqual([
      { encrypted: false, reasons: ["copying-not-allowed"] },
      { encrypted: false, reasons: [] },
    ]);
  });

  it("summarises with a permissions password given after the model moved to the text module", async () => {
    const client = await openedWithComment();
    await client.editInTextCopy({ text: true });
    await authenticateOwner(client, OWNER);
    expect(await summarised(client)).toEqual({ encrypted: false, reasons: [] });
  });

  it("keeps the permissions password and the added sources past a save that rewrites the file", async () => {
    const client = await openedWithComment();
    await authenticateOwner(client, OWNER);
    const source = await client.addSource(await read("fixtures/golden/examples/hello.pdf"));
    const copy = await client.copyEdits({ mode: "fullRewrite" });
    await client.adoptEdits(copy.token);
    // The summary moves the model to a copy opened from the saved file.
    const summary = await summarised(client);
    const insert = { op: "insertPagesFrom", args: { source: source.id, pages: source.pages, at: "end" } } as Op;
    const inserted = await client.applyEdit([insert], { label: "Insert" });
    expect([summary.reasons, inserted.pages.length > 0]).toEqual([[], true]);
  });

  it("keeps an empty permissions password past a save that rewrites the file", async () => {
    rpc = await testViewer("pdfium");
    await rpc.open(await read("fixtures/encrypted/r4-aes-128-empty-owner.pdf"));
    await authenticateOwner(rpc, "");
    const copy = await rpc.copyEdits({ mode: "fullRewrite" });
    await rpc.adoptEdits(copy.token);
    await rpc.editInTextCopy({ text: true });
    expect((await documentSecurity(rpc)).info?.openedWith).toBe("owner");
  });

  it("exports its comments, the session's included", async () => {
    const client = await openedWithComment();
    const xfdf = new TextDecoder().decode(await client.exportComments({ format: "xfdf" }));
    expect(xfdf).toContain("Check this");
  });

  it("plans a form data import", async () => {
    const client = await openedWithComment();
    const answers = new TextDecoder().decode(await client.exportFormData("xfdf"));
    const plan = await client.planFormImport(new TextEncoder().encode(answers.replace("Ada", "Grace")));
    expect(plan.ops).toMatchObject([{ op: "setFieldValue", args: { value: { type: "text", value: "Grace" } } }]);
  });
});
