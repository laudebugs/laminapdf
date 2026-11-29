// Authoring form fields (E9b): createField and deleteField edits through apply over
// fixtures/forms/blank-page.pdf and nested-names.pdf, saved and reopened. A test's title starts with
// the capability it proves (its tag: capability E.01, column pdf), which `cargo xtask capabilities`
// counts.
import { Document, type FormField, init, isLaminaPdfError } from "@laminapdf/sdk";
import { beforeAll, describe, expect, it } from "vitest";
import { read, thrown } from "./helpers.js";

beforeAll(() => init({ extract: true }));

function open(name: string): Document {
  return Document.open(read(`fixtures/forms/${name}`));
}

function field(doc: Document, name: string): FormField {
  const found = doc.formFields().fields.find((f) => f.name === name);
  if (found === undefined) throw new Error(`no field ${name}`);
  return found;
}

function widget(doc: Document, y: number) {
  const page = doc.pages[0]?.id ?? "";
  return { page, rect: { x0: 140, y0: y, x1: 300, y1: y + 20 } };
}

describe("field authoring", () => {
  it("[cap E.01 pdf write] creates a text field with its tooltip and value, which a save keeps", () => {
    using doc = open("blank-page.pdf");
    const edited = doc.apply([
      {
        op: "createField",
        args: {
          name: "contact.email",
          kind: { type: "text", maxLen: 40 },
          widgets: [widget(doc, 700)],
          tooltip: "Email address",
          value: { type: "text", value: "ada@example.org" },
        },
      },
    ]);
    using again = Document.open(doc.save({ mode: "incremental" }));
    const made = field(again, "contact.email");
    expect([edited.createdFields?.length, made.kind, made.value, made.tooltip]).toEqual([
      1,
      "text",
      { type: "text", value: "ada@example.org" },
      "Email address",
    ]);
  });

  it("[cap E.02 pdf write] creates a check box and a radio group, each widget with its state", () => {
    using doc = open("blank-page.pdf");
    doc.apply([
      { op: "createField", args: { name: "agree", kind: { type: "checkBox" }, widgets: [widget(doc, 620)] } },
      {
        op: "createField",
        args: {
          name: "size",
          kind: { type: "radioGroup" },
          widgets: [
            { ...widget(doc, 580), export: "small" },
            { ...widget(doc, 540), export: "large" },
          ],
          value: { type: "button", value: "large" },
        },
      },
    ]);
    using again = Document.open(doc.save({ mode: "incremental" }));
    expect([
      field(again, "agree").kind,
      field(again, "size").kind,
      field(again, "size").widgets.map((w) => w.state),
    ]).toEqual(["checkBox", "radioGroup", ["Off", "large"]]);
  });

  it("[cap E.03 pdf write] creates a combo box and a list box with their options", () => {
    using doc = open("blank-page.pdf");
    const options = [{ export: "uk", display: "United Kingdom" }, { export: "fr" }];
    doc.apply([
      {
        op: "createField",
        args: { name: "country", kind: { type: "comboBox", options }, widgets: [widget(doc, 500)] },
      },
      {
        op: "createField",
        args: { name: "langs", kind: { type: "listBox", options, multiSelect: true }, widgets: [widget(doc, 460)] },
      },
    ]);
    using again = Document.open(doc.save({ mode: "incremental" }));
    expect([field(again, "country").kind, field(again, "langs").kind]).toEqual(["comboBox", "listBox"]);
  });

  it("[cap E.04 pdf write] creates a push button with a caption and a submit action", () => {
    using doc = open("blank-page.pdf");
    doc.apply([
      {
        op: "createField",
        args: {
          name: "send",
          kind: {
            type: "pushButton",
            caption: "Send",
            action: { type: "submitForm", url: "https://example.org/form", format: "xfdf" },
          },
          widgets: [widget(doc, 420)],
        },
      },
    ]);
    using again = Document.open(doc.save({ mode: "incremental" }));
    const send = field(again, "send");
    expect([send.kind, again.formActions(send.id).length]).toEqual(["pushButton", 1]);
  });

  it("[cap L.06 pdf write] writes the tooltip a screen reader says", () => {
    using doc = open("blank-page.pdf");
    doc.apply([
      {
        op: "createField",
        args: { name: "name", kind: { type: "text" }, widgets: [widget(doc, 700)], tooltip: "Your full name" },
      },
    ]);
    using again = Document.open(doc.save({ mode: "incremental" }));
    expect(field(again, "name").tooltip).toEqual("Your full name");
  });

  it("refuses a name a field holds, and a name below a field that has widgets", () => {
    using doc = open("nested-names.pdf");
    const attempt = (name: string) =>
      thrown(() =>
        doc.apply([{ op: "createField", args: { name, kind: { type: "text" }, widgets: [widget(doc, 300)] } }]),
      );
    const codes = ["notes", "notes.extra", "a..b"].map((name) => {
      const e = attempt(name);
      return isLaminaPdfError(e) ? e.code : "other";
    });
    expect(codes).toEqual(["field-name-taken", "field-name-invalid", "field-name-invalid"]);
  });

  it("deletes a field and the parents it leaves empty, and undoes it", () => {
    using doc = open("nested-names.pdf");
    doc.apply([
      { op: "deleteField", args: { field: field(doc, "address.geo.lat").id } },
      { op: "deleteField", args: { field: field(doc, "address.geo.lng").id } },
    ]);
    const after = doc.formFields().fields.map((f) => f.name);
    doc.undo();
    expect([after, doc.formFields().fields.length]).toEqual([["address.street", "notes"], 4]);
  });
});
