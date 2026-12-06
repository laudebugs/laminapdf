import { WATERMARK_DEFAULT } from "@laminapdf/ui/editing";
import { afterEach, describe, expect, it, vi } from "vitest";
import { FontRegistry } from "../../src/fonts/registry.ts";
import * as images from "../../src/images.ts";
import { PageMarksController } from "../../src/page-marks/controller.ts";

/** A promise settled from outside. */
function gate<T = void>() {
  let open: (value: T) => void = () => undefined;
  const promise = new Promise<T>((resolve) => {
    open = resolve;
  });
  return { promise, open };
}

vi.mock("../../src/images.ts", async (original) => ({
  ...(await original<typeof import("../../src/images.ts")>()),
  readImage: vi.fn(),
}));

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

  describe("editing a picture mark in a reopened file", () => {
    afterEach(() => vi.unstubAllGlobals());

    const BLOB = "ab".repeat(32);
    const mark = { watermark: { mark: { image: { blob: BLOB } } } };

    /** The picture the open dialog starts on, when it is a watermark's edit. */
    function pictureOf(marks: PageMarksController) {
      const start = marks.getState().dialog?.start;
      return start?.mode === "edit" && start.edit.tab === "watermark" ? start.edit.image : undefined;
    }

    function controller(picture: ((index: number, id: string) => Promise<Uint8Array | undefined>) | undefined) {
      const addBlob = vi.fn(async () => BLOB);
      const engine = {
        getState: () => ({ pages: [{ id: "p1", label: "1" }], fileName: "report.pdf" }),
        pageMarks: async () => [[{ id: "logo", mark, hideable: false }]],
        wouldViolate: async () => [],
        conformance: async () => ({}),
        addBlob,
        pageMarkPicture: picture,
      };
      const viewer = { edits: { getState: () => ({ history: { position: 0 } }), subscribe: () => () => undefined } };
      const content = { documentFonts: { idOf: () => undefined } };
      const marks = new PageMarksController(engine as never, viewer as never, content as never, {} as never);
      return { marks, addBlob, engine };
    }

    it("shows the picture the file keeps and puts its bytes back in the document", async () => {
      vi.mocked(images.readImage).mockResolvedValue({
        name: "Picture",
        bytes: new Uint8Array([1, 2, 3]),
        type: "image/png",
        width: 10,
        height: 20,
      });
      vi.stubGlobal("URL", { createObjectURL: () => "blob:picture", revokeObjectURL: () => undefined });
      const { marks, addBlob } = controller(async () => new Uint8Array([1, 2, 3]));
      await marks.openManage();

      await marks.edit("logo");

      expect(addBlob).toHaveBeenCalledWith(new Uint8Array([1, 2, 3]));
      expect(pictureOf(marks)?.width).toBe(10);
      marks.dispose();
    });

    it("opens the dialog once when Edit is pressed twice while the picture is read", async () => {
      vi.mocked(images.readImage).mockResolvedValue({
        name: "Picture",
        bytes: new Uint8Array([1]),
        type: "image/png",
        width: 1,
        height: 1,
      });
      vi.stubGlobal("URL", { createObjectURL: () => "blob:picture", revokeObjectURL: () => undefined });
      const { marks } = controller(async () => new Uint8Array([1]));
      await marks.openManage();

      await Promise.all([marks.edit("logo"), marks.edit("logo")]);

      expect(marks.getState().dialog?.opening).toBe(1);
      marks.dispose();
    });

    it("opens without a picture when the engine can't read it", async () => {
      const { marks, addBlob } = controller(undefined);
      await marks.openManage();

      await marks.edit("logo");

      expect(addBlob).not.toHaveBeenCalled();
      expect(pictureOf(marks)).toBeUndefined();
      marks.dispose();
    });
  });
});
