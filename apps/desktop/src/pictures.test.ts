// The OS's pictures in the webview (pictures.ts) over Tauri's mocked IPC and events: the real
// `tauriShell()`, the main process's events and answers as src-tauri/src/pictures.rs sends them.

import { emit } from "@tauri-apps/api/event";
import { clearMocks, mockConvertFileSrc, mockIPC, mockWindows } from "@tauri-apps/api/mocks";
import { afterEach, beforeAll, beforeEach, describe, expect, it } from "vitest";
import { tauriShell } from "./engine/tauri-shell.ts";
import { clipboardPicture, isPictureKey, listenForPictures, PICTURE_EVENT } from "./pictures.ts";

const PNG = new Uint8Array([0x89, 0x50, 0x4e, 0x47]);

/** What the main process answers: what `clipboard_picture` found, and whether the picture can be taken. */
let main: { clipboard: { name: string; id: number | null } | null; kept: boolean };
let taken: unknown[] = [];
let commands: string[] = [];

/** Lets the mocked events' handlers and their promises run. */
const settle = () => new Promise((resolve) => setTimeout(resolve, 0));

beforeAll(() => {
  // Tauri's mocks install themselves on `window`, which Node lacks; a key's target is no element.
  Object.assign(globalThis, { window: globalThis, Element: class {} });
});

beforeEach(() => {
  main = { clipboard: null, kept: true };
  commands = [];
  taken = [];
  mockConvertFileSrc("macos");
  mockWindows("main");
  mockIPC(
    (command, args) => {
      commands.push(command);
      if (command === "clipboard_picture") return main.clipboard;
      if (command === "take_picture") {
        taken.push((args as { id: number }).id);
        if (!main.kept) throw new Error("no picture is waiting for this window");
        return PNG.buffer;
      }
      return undefined;
    },
    { shouldMockEvents: true },
  );
});

afterEach(() => clearMocks());

/** Handlers that place a picture when `places`, and record what they were given. */
function recorder(places: boolean) {
  const seen = { placed: [] as { name: string; size: number; at: unknown }[], refused: [] as (readonly string[])[] };
  return {
    seen,
    handlers: {
      places: () => places,
      place: (file: File, at: unknown) => {
        seen.placed.push({ name: file.name, size: file.size, at });
      },
      refused: (names: readonly string[]) => seen.refused.push(names),
    },
  };
}

describe("listenForPictures", () => {
  it("places a dropped picture's bytes where it was dropped, by its name", async () => {
    const { seen, handlers } = recorder(true);
    await listenForPictures(tauriShell(), handlers);
    await emit(PICTURE_EVENT, { name: "photo.heic", id: 3, x: 120, y: 80 });
    await settle();
    expect([seen.placed, taken]).toEqual([[{ name: "photo.heic", size: 4, at: { clientX: 120, clientY: 80 } }], [3]]);
  });

  it("names a picture dropped outside Edit mode as a file that doesn't open, and never takes it", async () => {
    const { seen, handlers } = recorder(false);
    await listenForPictures(tauriShell(), handlers);
    await emit(PICTURE_EVENT, { name: "photo.png", id: 0, x: 0, y: 0 });
    await settle();
    expect([seen.refused, taken]).toEqual([[["photo.png"]], []]);
  });

  it("names a picture it couldn't take", async () => {
    main.kept = false;
    const { seen, handlers } = recorder(true);
    await listenForPictures(tauriShell(), handlers);
    await emit(PICTURE_EVENT, { name: "photo.png", id: 0, x: 0, y: 0 });
    await settle();
    expect([seen.placed.length, seen.refused]).toEqual([0, [["photo.png"]]]);
  });
});

describe("clipboardPicture", () => {
  it("takes the clipboard's picture by the id and name the main process gives it", async () => {
    main.clipboard = { name: "Pasted picture.png", id: 7 };
    const pasted = await clipboardPicture(tauriShell());
    const file = pasted !== undefined && "file" in pasted ? pasted.file : undefined;
    expect([file?.name, file?.size, taken]).toEqual(["Pasted picture.png", 4, [7]]);
  });

  it("names a copied file that isn't a picture, and takes nothing", async () => {
    main.clipboard = { name: "report.docx", id: null };
    expect([await clipboardPicture(tauriShell()), commands]).toEqual([
      { refused: "report.docx" },
      ["clipboard_picture"],
    ]);
  });

  it("names a copied picture it couldn't take", async () => {
    main = { clipboard: { name: "huge.tiff", id: 0 }, kept: false };
    expect(await clipboardPicture(tauriShell())).toEqual({ refused: "huge.tiff" });
  });

  it("answers nothing, and takes nothing, when the clipboard holds no picture", async () => {
    const pasted = await clipboardPicture(tauriShell());
    expect([pasted, commands]).toEqual([undefined, ["clipboard_picture"]]);
  });
});

describe("isPictureKey", () => {
  const press = (keys: { ctrlKey?: boolean; metaKey?: boolean }, target: EventTarget | null = null) => ({
    key: "v",
    code: "KeyV",
    ctrlKey: false,
    metaKey: false,
    altKey: false,
    shiftKey: false,
    target,
    ...keys,
  });

  it("takes ⌘V on macOS and Ctrl+V elsewhere, and neither the other way round", () => {
    const answers = [
      isPictureKey(press({ metaKey: true }), "mac"),
      isPictureKey(press({ ctrlKey: true }), "other"),
      isPictureKey(press({ ctrlKey: true }), "mac"),
      isPictureKey(press({ metaKey: true }), "other"),
    ];
    expect(answers).toEqual([true, true, false, false]);
  });
});
