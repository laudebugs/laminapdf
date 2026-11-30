// Configuring form fields (E9e): updateFieldDef, renameField, moveWidget, addWidget and
// removeWidget edits through apply over fixtures/forms/blank-page.pdf, fields.pdf and
// nested-names.pdf, saved and reopened. A test's title starts with the capability it proves (its
// tag: capability E.01, column pdf), which `cargo xtask capabilities` counts.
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

function reopened(doc: Document): Document {
  return Document.open(doc.save({ mode: "incremental" }));
}

function widget(doc: Document, y: number) {
  const page = doc.pages[0]?.id ?? "";
  return { page, rect: { x0: 140, y0: y, x1: 300, y1: y + 20 } };
}

function code(run: () => unknown): string {
  const e = thrown(run);
  return isLaminaPdfError(e) ? e.code : "other";
}

describe("field configuration", () => {
  it("[cap E.01 pdf round-trip] sets a text field's tooltip, flags, length and default, which a save keeps", () => {
    using doc = open("blank-page.pdf");
    doc.apply([{ op: "createField", args: { name: "name", kind: { type: "text" }, widgets: [widget(doc, 700)] } }]);
    doc.apply([
      {
        op: "updateFieldDef",
        args: {
          field: field(doc, "name").id,
          tooltip: "Your full name",
          flags: 2,
          maxLen: 30,
          defaultValue: { type: "text", value: "Ada" },
          textStyle: { size: 12, align: "center" },
        },
      },
    ]);
    using again = reopened(doc);
    const f = field(again, "name");
    expect([f.tooltip, f.required, f.maxLen, f.defaultValue]).toEqual([
      "Your full name",
      true,
      30,
      { type: "text", value: "Ada" },
    ]);
  });

  it("[cap E.01 pdf round-trip] removes an entry with null, and refuses a value the new length would cut", () => {
    using doc = open("blank-page.pdf");
    doc.apply([
      {
        op: "createField",
        args: {
          name: "code",
          kind: { type: "text", maxLen: 10 },
          widgets: [widget(doc, 700)],
          tooltip: "Code",
          value: { type: "text", value: "abcdef" },
        },
      },
    ]);
    const id = field(doc, "code").id;
    const refused = code(() => doc.apply([{ op: "updateFieldDef", args: { field: id, maxLen: 3 } }]));
    doc.apply([{ op: "updateFieldDef", args: { field: id, tooltip: null, maxLen: null } }]);
    using again = reopened(doc);
    const f = field(again, "code");
    expect([refused, f.tooltip, f.maxLen]).toEqual(["field-value-invalid", undefined, undefined]);
  });

  it("[cap E.01 pdf round-trip] renames a field to the root and under new parents, keeping what it inherited", () => {
    using doc = open("nested-names.pdf");
    doc.apply([
      { op: "renameField", args: { field: field(doc, "address.street").id, name: "street" } },
      { op: "renameField", args: { field: field(doc, "notes").id, name: "address.geo.altitude.notes" } },
    ]);
    using again = reopened(doc);
    const names = again.formFields().fields.map((f) => f.name);
    expect(names).toEqual(expect.arrayContaining(["street", "address.geo.altitude.notes", "address.geo.lat"]));
    expect(field(again, "street").value).toEqual({ type: "text", value: "inherited" });
  });

  it("[cap E.01 pdf write] refuses a name a field holds, and one that is not a name", () => {
    using doc = open("nested-names.pdf");
    const id = field(doc, "notes").id;
    const codes = ["address.street", "a..b", "address.street.below"].map((name) =>
      code(() => doc.apply([{ op: "renameField", args: { field: id, name } }])),
    );
    expect(codes).toEqual(["field-name-taken", "field-name-invalid", "field-name-invalid"]);
  });

  it("[cap E.01 pdf round-trip] moves a widget and shows a text field a second time", () => {
    using doc = open("fields.pdf");
    const name = field(doc, "name");
    const edited = doc.apply([
      { op: "moveWidget", args: { widget: name.widgets[0]?.id ?? "", rect: { x0: 100, y0: 600, x1: 400, y1: 640 } } },
      {
        op: "addWidget",
        args: { field: name.id, widget: { page: doc.pages[1]?.id ?? "", rect: { x0: 60, y0: 300, x1: 260, y1: 320 } } },
      },
    ]);
    using again = reopened(doc);
    const f = field(again, "name");
    expect([f.widgets.length, edited.createdFields?.length, edited.createdAnnotations?.length]).toEqual([2, 1, 1]);
  });

  it("[cap E.02 pdf round-trip] adds a radio option and removes another, then updates a check box", () => {
    using doc = open("fields.pdf");
    const colour = field(doc, "colour");
    const size = field(doc, "size");
    doc.apply([
      {
        op: "addWidget",
        args: {
          field: colour.id,
          widget: { page: doc.pages[0]?.id ?? "", rect: { x0: 60, y0: 300, x1: 76, y1: 316 }, export: "blue" },
        },
      },
      { op: "removeWidget", args: { widget: size.widgets[1]?.id ?? "" } },
      { op: "updateFieldDef", args: { field: field(doc, "agree").id, tooltip: "I agree" } },
    ]);
    using again = reopened(doc);
    expect([
      field(again, "colour").widgets.length,
      field(again, "size").widgets.length,
      field(again, "agree").tooltip,
    ]).toEqual([4, 1, "I agree"]);
  });

  it("[cap E.02 pdf write] refuses the last widget of a field and an export value a button has", () => {
    using doc = open("fields.pdf");
    const name = field(doc, "name");
    const colour = field(doc, "colour");
    const duplicate = colour.options[0]?.export ?? "red";
    const codes = [
      code(() => doc.apply([{ op: "removeWidget", args: { widget: name.widgets[0]?.id ?? "" } }])),
      code(() =>
        doc.apply([
          {
            op: "addWidget",
            args: {
              field: colour.id,
              widget: { page: doc.pages[0]?.id ?? "", rect: { x0: 60, y0: 300, x1: 76, y1: 316 }, export: duplicate },
            },
          },
        ]),
      ),
    ];
    expect(codes).toEqual(["invalid-op", "invalid-op"]);
  });

  it("[cap E.03 pdf round-trip] replaces a combo box's options and refuses a value they drop", () => {
    using doc = open("fields.pdf");
    const country = field(doc, "country");
    const kept = country.options.map((o) => ({ export: o.export, display: o.display }));
    // The fixture's combo box is editable, so its value (US) is valid whatever the options are.
    // Without the Edit flag the value must be one of them.
    doc.apply([{ op: "updateFieldDef", args: { field: country.id, flags: 0 } }]);
    const dropped = code(() =>
      doc.apply([{ op: "updateFieldDef", args: { field: country.id, options: [{ export: "XX" }] } }]),
    );
    doc.apply([
      { op: "updateFieldDef", args: { field: country.id, options: [...kept, { export: "DE", display: "Germany" }] } },
    ]);
    using again = reopened(doc);
    expect([dropped, field(again, "country").options.length]).toEqual(["field-value-invalid", kept.length + 1]);
  });

  it("[cap E.03 pdf round-trip] lets an editable combo box drop the option its value names", () => {
    using doc = open("fields.pdf");
    const country = field(doc, "country");
    doc.apply([{ op: "updateFieldDef", args: { field: country.id, options: [{ export: "XX" }] } }]);
    using again = reopened(doc);
    expect(field(again, "country").options.map((o) => o.export)).toEqual(["XX"]);
  });

  it("[cap E.04 pdf round-trip] changes a push button's caption and action", () => {
    using doc = open("fields.pdf");
    const submit = field(doc, "submit");
    doc.apply([
      {
        op: "updateFieldDef",
        args: {
          field: submit.id,
          caption: "Send now",
          action: { type: "submitForm", url: "https://example.org/changed", format: "xfdf" },
        },
      },
    ]);
    using again = reopened(doc);
    // The caption isn't in the field view; the Rust golden and round-trip case read it.
    const actions = JSON.stringify(again.formActions(field(again, "submit").id));
    expect(actions).toContain("https://example.org/changed");
  });

  it("undoes each configuration edit to the file it started from", () => {
    using doc = open("fields.pdf");
    const before = doc.save({ mode: "incremental" });
    using fresh = Document.open(before);
    const name = field(fresh, "name");
    fresh.apply([
      { op: "updateFieldDef", args: { field: name.id, tooltip: "x" } },
      { op: "renameField", args: { field: name.id, name: "full.name" } },
    ]);
    fresh.undo();
    fresh.undo();
    expect(fresh.formFields().fields.map((f) => f.name)).toEqual(doc.formFields().fields.map((f) => f.name));
  });
});
