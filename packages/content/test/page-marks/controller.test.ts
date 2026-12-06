import { WATERMARK_DEFAULT } from "@laminapdf/ui/editing";
import { describe, expect, it, vi } from "vitest";
import { FontRegistry } from "../../src/fonts/registry.ts";
import { PageMarksController } from "../../src/page-marks/controller.ts";

/** A promise settled from outside. */
function gate<T = void>() {
  let open: (value: T) => void = () => undefined;
  const promise = new Promise<T>((resolve) => {
    open = resolve;
  });
  return { promise, open };
}

describe("Page marks controller", () => {
  it("offers neither symbol subset in its font selects", () => {
    const registry = new FontRegistry();
    const viewer = { edits: { getState: () => ({ history: { position: 0 } }), subscribe: () => () => undefined } };
    const content = { registry, fonts: () => registry.list() };
    const marks = new PageMarksController({} as never, viewer as never, content as never, {} as never);
    const ids = marks.fonts().map((font) => font.id);
    expect(ids).toContain("noto-sans-symbols-2");
    expect(ids).not.toContain("noto-sans-math-symbols");
    expect(ids).not.toContain("noto-sans-symbols");
    marks.dispose();
  });

  it("keeps the signatures a mark would break when the file's claims can't be read", async () => {
    const violation = { restriction: "certified-no-changes", signature: { revision: 1 } };
    const engine = {
      getState: () => ({ pages: [{ id: "p1", label: "1" }], fileName: "signed.pdf" }),
      wouldViolate: async () => [violation],
      conformance: async () => Promise.reject(new Error("unreadable")),
    };
    const viewer = { edits: { getState: () => ({ history: { position: 0 } }), subscribe: () => () => undefined } };
    const marks = new PageMarksController(engine as never, viewer as never, {} as never, {} as never);

    marks.openAdd("watermark");

    await vi.waitFor(() =>
      expect(marks.getState().dialog?.signed).toEqual([{ restriction: "certified-no-changes", revision: 1 }]),
    );
    expect(marks.getState().dialog?.canHide).toBe(false);
    marks.dispose();
  });

  it("closes the dialog when Apply was pressed before the file's answer arrived", async () => {
    const probe = gate<unknown>();
    const edit = gate();
    const engine = {
      getState: () => ({ pages: [{ id: "p1", label: "1" }], fileName: "report.pdf" }),
      wouldViolate: () => probe.promise.then(() => []),
      conformance: () => probe.promise.then(() => ({})),
    };
    const apply = vi.fn(() => edit.promise);
    const viewer = {
      edits: { getState: () => ({ history: { position: 0 } }), subscribe: () => () => undefined, apply },
    };
    const content = {
      documentFonts: { forText: async () => ({ fonts: ["helvetica"], missing: [] }) },
      pageIdOf: () => "p1",
    };
    const toasts = { add: vi.fn() };
    const marks = new PageMarksController(engine as never, viewer as never, content as never, { toasts } as never);

    marks.openAdd("watermark");
    const applying = marks.apply({
      tab: "watermark",
      values: { ...WATERMARK_DEFAULT, text: "DRAFT" },
      image: undefined,
      pages: [0],
    });
    await vi.waitFor(() => expect(apply).toHaveBeenCalled());
    // The probe answers while the edit is being made, and replaces the dialog's object.
    probe.open(undefined);
    await vi.waitFor(() => expect(marks.getState().dialog?.canHide).toBe(true));
    edit.open();
    await applying;

    expect(marks.getState().dialog).toBeUndefined();
    expect(marks.getState().working).toBeUndefined();
    expect(toasts.add).toHaveBeenCalledOnce();
    marks.dispose();
  });
});
