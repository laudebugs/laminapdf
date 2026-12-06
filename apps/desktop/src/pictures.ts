// Pictures from outside the webview for Edit mode (E6j): one dropped on the window from Finder,
// Explorer or a file manager, and one on the OS clipboard. Tauri takes the OS's file drops before
// the webview sees them, and WebKitGTK sends no paste event outside a text field, so the main
// process reads each picture (src-tauri/src/pictures.rs) and keeps it for this window. The webview
// takes its bytes with `take_picture` and never learns the path.

import { bindingKey, isEditable, type KeyPlatform, type KeyPress, pressKey } from "@laminapdf/ui";
import type { DesktopShell } from "./engine/desktop-engine-client.ts";

/** A picture dropped on this window; the same name as src-tauri/src/pictures.rs's. */
export const PICTURE_EVENT = "open://picture";

/** What `PICTURE_EVENT` carries: the file's name, its id, and where it was dropped, in CSS pixels. */
export interface DroppedPicture {
  readonly name: string;
  readonly id: number;
  readonly x: number;
  readonly y: number;
}

/** The picture `id` the main process keeps for this window, as a file named `name`. */
export async function takePicture(shell: DesktopShell, id: number, name: string): Promise<File> {
  const bytes = await shell.invoke<ArrayBuffer>("take_picture", { id });
  return new File([bytes], name);
}

/** The OS clipboard's picture, or the name of a copied file that isn't one or can't be read. */
export type Pasted = { readonly file: File } | { readonly refused: string };

/** What the OS clipboard holds for Edit mode; undefined when it holds no picture and no file. */
export async function clipboardPicture(shell: DesktopShell): Promise<Pasted | undefined> {
  const clipped = await shell.invoke<{ name: string; id: number | null } | null>("clipboard_picture");
  if (clipped === null) return undefined;
  if (clipped.id === null) return { refused: clipped.name };
  try {
    return { file: await takePicture(shell, clipped.id, clipped.name) };
  } catch (error) {
    console.warn("taking the clipboard's picture failed", error);
    return { refused: clipped.name };
  }
}

/**
 * Whether `event` is a paste the page itself should take: ⌘V or Ctrl+V outside a text field, where
 * the field pastes text as it does anywhere else.
 */
export function isPictureKey(event: KeyPress & { readonly target: EventTarget | null }, keys: KeyPlatform): boolean {
  return pressKey(event) === bindingKey("Mod+V", keys) && !isEditable(event.target);
}

/** What the window does with the pictures dropped on it. */
export interface PictureHandlers {
  /** Whether a picture dropped now goes on the page: Edit mode is on and the document can change. */
  places(): boolean;
  /** Places `file`, dropped at `at`. */
  place(file: File, at: { readonly clientX: number; readonly clientY: number }): void;
  /** Names files that didn't open. */
  refused(names: readonly string[]): void;
}

/**
 * Hands each picture dropped on the window to `handlers`, taking its bytes only when it is placed:
 * one refused is never read. Returns the unsubscribe.
 */
export function listenForPictures(shell: DesktopShell, handlers: PictureHandlers): Promise<() => void> {
  return shell.listen<DroppedPicture>(PICTURE_EVENT, (dropped) => {
    if (!handlers.places()) return handlers.refused([dropped.name]);
    void takePicture(shell, dropped.id, dropped.name).then(
      (file) => handlers.place(file, { clientX: dropped.x, clientY: dropped.y }),
      (error: unknown) => {
        console.warn("taking a dropped picture failed", error);
        handlers.refused([dropped.name]);
      },
    );
  });
}
