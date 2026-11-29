// The desktop's attachment and initial-view host: the files read as the edits leave them, and Add
// file… attaching what the main process kept the engine's copy of.
import { describe, expect, it, vi } from "vitest";
import { DesktopNavigation, desktopAttachmentsIo } from "./navigation.tsx";

const FILE = { id: "a1", name: "data.csv", embedded: true, hasChecksum: false, holders: [] };

/** A client that answers the reads, and lets a test fire its `edit` event. */
function reader(files: unknown[] = [FILE]) {
  let edited: () => void = () => undefined;
  const client = {
    document: { pages: [{ id: "p1.0" }, { id: "p2.0", label: "ii" }] },
    attachments: vi.fn().mockImplementation(() => Promise.resolve(files)),
    attachmentLimit: vi.fn().mockResolvedValue(1000),
    attachmentChecksum: vi.fn().mockResolvedValue("matches"),
    initialView: vi.fn().mockResolvedValue({ open: { kind: "default" } }),
    pickAttachments: vi.fn(),
    saveAttachment: vi.fn(),
    on: vi.fn((_event: string, listener: () => void) => {
      edited = listener;
      return () => {
        edited = () => undefined;
      };
    }),
  };
  const edits = { apply: vi.fn().mockResolvedValue(undefined), undo: vi.fn().mockResolvedValue(undefined) };
  const navigation = new DesktopNavigation(client as never, { edits } as never);
  return { navigation, client, edits, edited: () => edited() };
}

const settle = () => new Promise((resolve) => setTimeout(resolve, 0));

describe("the desktop's attachments reader", () => {
  it("should read the files, the limit and the pages when the document shows", async () => {
    const { navigation } = reader();
    await settle();
    const state = navigation.getState();
    expect([state.attachments, state.attachmentLimit, state.pages]).toEqual([
      [FILE],
      1000,
      [{ id: "p1.0" }, { id: "p2.0", label: "ii" }],
    ]);
  });

  it("should read the files again after an edit, and tell its listeners", async () => {
    const { navigation, client, edited } = reader();
    await settle();
    const listener = vi.fn();
    navigation.subscribe(listener);
    client.attachments.mockResolvedValue([]);
    edited();
    await settle();
    expect([navigation.getState().attachments, listener.mock.calls.length > 0]).toEqual([[], true]);
  });

  it("should stop reading once another document shows", async () => {
    const { navigation, client, edited } = reader();
    await settle();
    navigation.dispose();
    client.attachments.mockClear();
    client.attachments.mockResolvedValue([]);
    edited();
    await settle();
    expect([client.attachments.mock.calls.length, navigation.getState().attachments]).toEqual([0, [FILE]]);
  });

  it("should use the last good answer when the read after it failed", async () => {
    const { navigation, client, edited } = reader();
    await settle();
    let answerFirst: (files: unknown[]) => void = () => undefined;
    client.attachments.mockImplementationOnce(() => new Promise((resolve) => (answerFirst = resolve)));
    edited();
    client.attachments.mockRejectedValueOnce(new Error("lost"));
    edited();
    await settle();
    answerFirst([]);
    await settle();
    expect(navigation.getState().attachments).toEqual([]);
  });

  it("should drop an answer older than one already used", async () => {
    const { navigation, client, edited } = reader();
    await settle();
    let answerFirst: (files: unknown[]) => void = () => undefined;
    client.attachments.mockImplementationOnce(() => new Promise((resolve) => (answerFirst = resolve)));
    edited();
    client.attachments.mockResolvedValueOnce([{ ...FILE, id: "a2" }]);
    edited();
    await settle();
    answerFirst([]);
    await settle();
    expect(navigation.getState().attachments).toEqual([{ ...FILE, id: "a2" }]);
  });

  it("should apply edits as steps of the edit session, and undo through it", async () => {
    const { navigation, edits } = reader();
    await navigation.applyEdits([{ op: "deleteAttachment", args: { attachment: "a1" } }], "Delete data.csv");
    navigation.undo();
    expect([edits.apply.mock.calls[0]?.[1], edits.undo.mock.calls.length]).toEqual(["Delete data.csv", 1]);
  });
});

describe("Add file… on the desktop", () => {
  it("should attach each picked file by the ID the engine kept its bytes under", async () => {
    const { navigation, client, edits } = reader();
    await settle();
    client.pickAttachments.mockResolvedValue([
      {
        name: "data.csv",
        size: 12,
        modifiedMs: Date.UTC(2026, 10, 27, 9, 12, 0),
        blob: "ab".repeat(32),
        tooLarge: false,
        limit: 1000,
      },
    ]);
    const toasts = { add: vi.fn() };
    await desktopAttachmentsIo(client as never, navigation, toasts as never).add?.();
    const op = edits.apply.mock.calls[0]?.[0][0];
    expect([op.op, op.args.name, op.args.file, op.args.mime, op.args.modified, op.args.attachTo]).toEqual([
      "attachFile",
      "data.csv",
      "ab".repeat(32),
      "text/csv",
      "D:20261127091200Z",
      "document",
    ]);
  });

  it("should say a file too large for the document isn't attached, and attach nothing", async () => {
    const { navigation, client, edits } = reader();
    await settle();
    client.pickAttachments.mockResolvedValue([
      { name: "huge.bin", size: 1e12, tooLarge: true, limit: 64 * 1024 * 1024 },
    ]);
    const toasts = { add: vi.fn() };
    await desktopAttachmentsIo(client as never, navigation, toasts as never).add?.();
    expect([edits.apply.mock.calls.length, toasts.add.mock.calls.length]).toEqual([0, 1]);
    expect(JSON.stringify(toasts.add.mock.calls[0])).toContain("64");
  });

  it("should say where a saved file went", async () => {
    const { navigation, client } = reader();
    client.saveAttachment.mockResolvedValue("data.csv");
    const toasts = { add: vi.fn() };
    await desktopAttachmentsIo(client as never, navigation, toasts as never).save({ ...FILE } as never);
    expect([client.saveAttachment.mock.calls[0], toasts.add.mock.calls.length]).toEqual([["a1", "data.csv"], 1]);
  });
});
