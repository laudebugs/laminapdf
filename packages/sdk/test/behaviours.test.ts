// Field behaviours, calculation order and tab order (E9g): setFieldBehaviour, setCalculationOrder and
// setTabOrder through apply over fixtures/forms/blank-page.pdf and scripts.pdf, saved and reopened,
// and read back by fieldBehaviour and calculationOrder. A test's title starts with the capability it
// proves (its tag: capability E.07, E.08 or E.09, column pdf), which `cargo xtask capabilities` counts.
import { Document, type FormField, init, isLaminaPdfError, type Op } from "@laminapdf/sdk";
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

function code(run: () => unknown): string {
  const e = thrown(run);
  return isLaminaPdfError(e) ? e.code : "other";
}

/** Three text fields, price, qty and total, one above the next. */
function made(): Document {
  const doc = blank();
  const page = doc.pages[0]?.id ?? "";
  const create = (name: string, y: number) => ({
    op: "createField" as const,
    args: { name, kind: { type: "text" as const }, widgets: [{ page, rect: { x0: 100, y0: y, x1: 300, y1: y + 20 } }] },
  });
  doc.apply([create("price", 100), create("qty", 140), create("total", 180)]);
  return doc;
}

type Format = NonNullable<Extract<Op, { op: "setFieldBehaviour" }>["args"]["format"]>;

/** A name `fieldBehaviour` reads, as the edit takes it: only a style a later version adds is "unknown". */
function known<T>(name: T): Exclude<T, "unknown"> {
  if (name === "unknown") throw new Error("a style this version doesn't write");
  return name as Exclude<T, "unknown">;
}

/** The `format` an edit takes, from what `fieldBehaviour` reads: the same shape, the names checked. */
function asFormat(read: NonNullable<ReturnType<Document["fieldBehaviour"]>["format"]>): Format {
  switch (read.type) {
    case "number":
      return { ...read, separator: known(read.separator), negative: known(read.negative) };
    case "percent":
      return { ...read, separator: known(read.separator) };
    case "date":
    case "time":
      return read;
    case "special":
      return { ...read, kind: known(read.kind) };
    default:
      throw new Error(`${read.type} is no format`);
  }
}

const dollars = { type: "number" as const, decimals: 2, currency: "$", prepend: true };

describe("field behaviours", () => {
  it("[cap E.07 pdf round-trip] writes a format and a validation that read back as given and survive a save", () => {
    using doc = made();
    const price = field(doc, "price").id;
    doc.apply([{ op: "setFieldBehaviour", args: { field: price, format: dollars, validate: { min: 0, max: 10000 } } }]);
    using again = reopened(doc);
    const id = field(again, "price").id;
    const b = again.fieldBehaviour(id);
    expect([
      b.format,
      b.keystroke,
      b.validate,
      b.notHandled,
      again.validateField(id, "99.999").shown,
      again.validateField(id, "20000").refused,
    ]).toEqual([
      { type: "number", decimals: 2, separator: "commaDot", negative: "minus", currency: "$", prepend: true },
      { type: "number", decimals: 2, separator: "commaDot", negative: "minus", currency: "$", prepend: true },
      { type: "range", min: 0, max: 10000 },
      [],
      "$100.00",
      "range",
    ]);
  });

  it("[cap E.07 pdf round-trip] writes each kind of format and reads each back", () => {
    const formats = [
      { type: "percent" as const, decimals: 1, separator: "dotComma" as const, prepend: true },
      { type: "date" as const, pattern: "mmmm d, yyyy" },
      { type: "time" as const, pattern: "h:MM tt" },
      { type: "special" as const, kind: "phone" as const },
    ];
    const read = formats.map((format) => {
      using doc = made();
      const id = field(doc, "qty").id;
      doc.apply([{ op: "setFieldBehaviour", args: { field: id, format } }]);
      using again = reopened(doc);
      return again.fieldBehaviour(field(again, "qty").id).format;
    });
    expect(read).toEqual([
      { type: "percent", decimals: 1, separator: "dotComma", prepend: true },
      { type: "date", pattern: "mmmm d, yyyy" },
      { type: "time", pattern: "h:MM tt" },
      { type: "special", kind: "phone" },
    ]);
  });

  it("[cap E.08 pdf round-trip] writes a calculation that totals when a price changes, and keeps it through a save", () => {
    using doc = made();
    const [price, qty, total] = [field(doc, "price").id, field(doc, "qty").id, field(doc, "total").id];
    doc.apply([
      { op: "setFieldBehaviour", args: { field: price, format: dollars } },
      { op: "setFieldBehaviour", args: { field: qty, format: { type: "number", decimals: 0 } } },
      {
        op: "setFieldBehaviour",
        args: { field: total, format: dollars, calculate: { function: "product", fields: ["price", "qty"] } },
      },
      { op: "setFieldValue", args: { field: price, value: { type: "text", value: "19.99" } } },
      { op: "setFieldValue", args: { field: qty, value: { type: "text", value: "3" } } },
    ]);
    using again = reopened(doc);
    const id = field(again, "total").id;
    expect([
      field(again, "total").value,
      again.fieldBehaviour(id).calculate,
      again.validateField(id, "59.97").shown,
    ]).toEqual([
      { type: "text", value: "59.97" },
      { type: "calculate", function: "product", fields: ["price", "qty"] },
      "$59.97",
    ]);
  });

  it("[cap E.08 pdf round-trip] sets the calculation order to the calculated fields, in the order given", () => {
    using doc = made();
    const [price, qty, total] = [field(doc, "price").id, field(doc, "qty").id, field(doc, "total").id];
    const sum = (fields: string[]) => ({ function: "sum" as const, fields });
    doc.apply([
      { op: "setFieldBehaviour", args: { field: qty, calculate: sum(["price"]) } },
      { op: "setFieldBehaviour", args: { field: total, calculate: sum(["price", "qty"]) } },
    ]);
    doc.apply([{ op: "setCalculationOrder", args: { fields: [total, qty] } }]);
    // price is first set, then qty, whose total reads qty: the order decides what total reads.
    doc.apply([{ op: "setFieldValue", args: { field: price, value: { type: "text", value: "2" } } }]);
    using again = reopened(doc);
    expect([field(again, "qty").value, field(again, "total").value]).toEqual([
      { type: "text", value: "2" },
      { type: "text", value: "2" },
    ]);
    expect(again.calculationOrder()).toEqual([total, qty]);
    expect(code(() => doc.apply([{ op: "setCalculationOrder", args: { fields: [total] } }]))).toBe("invalid-op");
  });

  it("[cap E.09 pdf round-trip] sets a page's tab order, and a custom one reorders its widgets", () => {
    using doc = made();
    const page = doc.pages[0]?.id ?? "";
    doc.apply([{ op: "setTabOrder", args: { page, order: { type: "columns" } } }]);
    expect(doc.tabOrder(0).tabs).toBe("column");
    const widgets = doc
      .formFields()
      .fields.flatMap((f) => f.widgets.map((w) => w.id))
      .reverse();
    doc.apply([{ op: "setTabOrder", args: { page, order: { type: "custom", widgets } } }]);
    using again = reopened(doc);
    const order = again.tabOrder(0);
    // The file is below PDF 2.0, which has no `/Tabs /A`: the page keeps no `/Tabs`, so its `/Annots` order rules.
    expect([order.tabs, order.widgets.map((w) => w.widget)]).toEqual([undefined, widgets]);
  });

  it("[cap E.09 pdf write] refuses a structure order on an untagged file and a custom order that misses a widget", () => {
    using doc = made();
    const page = doc.pages[0]?.id ?? "";
    const one = doc.formFields().fields[0]?.widgets[0]?.id ?? "";
    expect([
      code(() => doc.apply([{ op: "setTabOrder", args: { page, order: { type: "structure" } } }])),
      code(() => doc.apply([{ op: "setTabOrder", args: { page, order: { type: "custom", widgets: [one] } } }])),
    ]).toEqual(["tab-order-needs-structure", "tab-order-invalid"]);
  });

  it("[cap E.07 pdf write] replaces a script that is not a helper call and lists it as a warning", () => {
    using doc = Document.open(read("fixtures/forms/scripts.pdf"));
    const custom = field(doc, "custom");
    const applied = doc.apply([{ op: "setFieldBehaviour", args: { field: custom.id, format: dollars } }]);
    expect([doc.fieldBehaviour(custom.id).notHandled, applied.warnings?.map((w) => [w.code, w.data])]).toEqual([
      [],
      [["field-script-replaced", { scripts: [{ field: "custom", trigger: "F" }] }]],
    ]);
  });

  it("[cap E.07 pdf write] refuses a behaviour the helpers can't write or a field can't take", () => {
    using doc = made();
    const price = field(doc, "price").id;
    expect([
      code(() =>
        doc.apply([{ op: "setFieldBehaviour", args: { field: price, format: { type: "percent", decimals: 21 } } }]),
      ),
      code(() => doc.apply([{ op: "setFieldBehaviour", args: { field: price, validate: { min: 2, max: 1 } } }])),
      code(() =>
        doc.apply([
          { op: "setFieldBehaviour", args: { field: price, calculate: { function: "sum", fields: ["price"] } } },
        ]),
      ),
    ]).toEqual(["invalid-op", "invalid-op", "invalid-op"]);
  });

  it("[cap E.07 pdf write] takes what fieldBehaviour reads back as the edit: a format as it is, the others without their type", () => {
    using doc = made();
    const price = field(doc, "price").id;
    const qty = field(doc, "qty").id;
    doc.apply([{ op: "setFieldBehaviour", args: { field: price, format: dollars, validate: { min: 0, max: 100 } } }]);
    const read = doc.fieldBehaviour(price);
    if (read.format === undefined || read.validate?.type !== "range") throw new Error("nothing read");
    // The format is the edit's own shape; the validation is `{ min, max }` without its `type`.
    const { min, max } = read.validate;
    const validate = { ...(min === undefined ? {} : { min }), ...(max === undefined ? {} : { max }) };
    doc.apply([{ op: "setFieldBehaviour", args: { field: qty, format: asFormat(read.format), validate } }]);
    expect([doc.fieldBehaviour(qty).format, doc.fieldBehaviour(qty).validate]).toEqual([
      read.format,
      { type: "range", min: 0, max: 100 },
    ]);
  });

  it("[cap E.08 pdf write] refuses a calculation over its own field, a field above it or a field the form lacks", () => {
    using doc = made();
    const total = field(doc, "total").id;
    const sum = (fields: string[]) => ({ function: "sum" as const, fields });
    expect(
      [["total"], ["nothing"], ["price", "nothing"]].map((fields) =>
        code(() => doc.apply([{ op: "setFieldBehaviour", args: { field: total, calculate: sum(fields) } }])),
      ),
    ).toEqual(["invalid-op", "invalid-op", "invalid-op"]);
  });
});
