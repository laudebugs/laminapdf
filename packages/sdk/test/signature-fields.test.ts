// Signature fields (E9f): createField with a signature spec, and updateFieldDef's lock and seed,
// through apply over fixtures/forms/blank-page.pdf, saved and reopened. A test's title starts with
// the capability it proves (its tag: capability E.15, column pdf), which `cargo xtask
// capabilities` counts.
import { Document, type FormField, init, isLaminaPdfError } from "@laminapdf/sdk";
import { beforeAll, describe, expect, it } from "vitest";
import { read, thrown } from "./helpers.js";

beforeAll(() => init({ extract: true }));

function blank(): Document {
  return Document.open(read("fixtures/forms/blank-page.pdf"));
}

function field(doc: Document, name: string): FormField {
  const found = doc.formFields().fields.find((f) => f.name === name);
  if (found === undefined) throw new Error(`no field ${name}`);
  return found;
}

function reopened(doc: Document): Document {
  return Document.open(doc.save({ mode: "incremental" }));
}

function visible(doc: Document) {
  return { page: doc.pages[0]?.id ?? "", rect: { x0: 100, y0: 100, x1: 300, y1: 150 } };
}

function invisible(doc: Document) {
  return { page: doc.pages[0]?.id ?? "", rect: { x0: 0, y0: 0, x1: 0, y1: 0 } };
}

function code(run: () => unknown): string {
  const e = thrown(run);
  return isLaminaPdfError(e) ? e.code : "other";
}

describe("signature fields", () => {
  it("[cap E.15 pdf round-trip] creates a visible and an invisible signature field, which a save keeps unsigned", () => {
    using doc = blank();
    const applied = doc.apply([
      {
        op: "createField",
        args: { name: "approval", kind: { type: "signature" }, widgets: [visible(doc)], tooltip: "Approve" },
      },
      { op: "createField", args: { name: "countersign", kind: { type: "signature" }, widgets: [invisible(doc)] } },
    ]);
    using again = reopened(doc);
    const [approval, countersign] = [field(again, "approval"), field(again, "countersign")];
    const hidden = countersign.widgets[0]?.rect ?? [1, 1, 2, 2];
    expect([
      applied.createdFields?.length,
      approval.kind,
      approval.signed,
      approval.tooltip,
      approval.lock,
      approval.seed,
      countersign.kind,
      [hidden[2] - hidden[0], hidden[3] - hidden[1]],
    ]).toEqual([2, "signature", false, "Approve", undefined, undefined, "signature", [0, 0]]);
  });

  it("[cap E.15 pdf round-trip] writes a lock and seed values that read back as they were given", () => {
    using doc = blank();
    const lock = { action: "include" as const, fields: ["name", "address.city"], permission: 2 };
    const seed = {
      filter: "Adobe.PPKLite",
      subFilters: ["ETSI.CAdES.detached"],
      reasons: ["I approve", "I reviewed"],
      mdp: 2,
      required: ["subFilter", "reasons"] as ("subFilter" | "reasons")[],
    };
    doc.apply([
      { op: "createField", args: { name: "sig", kind: { type: "signature", lock, seed }, widgets: [visible(doc)] } },
    ]);
    using again = reopened(doc);
    expect([field(again, "sig").lock, field(again, "sig").seed]).toEqual([lock, seed]);
  });

  it("[cap E.15 pdf round-trip] changes and removes a lock and seed values", () => {
    using doc = blank();
    doc.apply([
      {
        op: "createField",
        args: {
          name: "sig",
          kind: { type: "signature", lock: { action: "all" }, seed: { reasons: ["a"] } },
          widgets: [visible(doc)],
        },
      },
    ]);
    const id = field(doc, "sig").id;
    doc.apply([
      { op: "updateFieldDef", args: { field: id, lock: { action: "exclude", fields: ["notes"] }, seed: null } },
    ]);
    using again = reopened(doc);
    expect([field(again, "sig").lock, field(again, "sig").seed]).toEqual([
      { action: "exclude", fields: ["notes"] },
      undefined,
    ]);
    doc.apply([{ op: "updateFieldDef", args: { field: id, lock: null } }]);
    expect(field(reopened(doc), "sig").lock).toBeUndefined();
  });

  it("[cap E.15 pdf write] refuses what a signature field cannot have", () => {
    using doc = blank();
    const create = (kind: object, widgets = [visible(doc)]) =>
      code(() => doc.apply([{ op: "createField", args: { name: "s", kind, widgets } }] as never));
    const text = doc.apply([
      { op: "createField", args: { name: "t", kind: { type: "text" }, widgets: [visible(doc)] } },
    ]);
    expect(text.createdFields?.length).toBe(1);
    expect([
      create({ type: "signature", lock: { action: "all", fields: ["a"] } }),
      create({ type: "signature", seed: { required: ["reasons"] } }),
      create({ type: "signature", seed: { mdp: 4 } }),
      create({ type: "signature" }, [visible(doc), visible(doc)]),
      code(() => doc.apply([{ op: "updateFieldDef", args: { field: field(doc, "t").id, lock: { action: "all" } } }])),
      code(() =>
        doc.apply([{ op: "createField", args: { name: "u", kind: { type: "text" }, widgets: [invisible(doc)] } }]),
      ),
    ]).toEqual(["invalid-op", "invalid-op", "invalid-op", "invalid-op", "invalid-op", "invalid-op"]);
  });

  it("undoes a signature field and its lock to the file it started from", () => {
    using doc = blank();
    const before = doc.save({ mode: "incremental" });
    doc.apply([
      {
        op: "createField",
        args: { name: "sig", kind: { type: "signature", lock: { action: "all" } }, widgets: [visible(doc)] },
      },
    ]);
    doc.undo();
    expect([doc.formFields().fields.length, doc.save({ mode: "incremental" }).length]).toEqual([0, before.length]);
  });
});
