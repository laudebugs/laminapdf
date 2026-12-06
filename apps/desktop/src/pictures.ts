// Pictures from outside the webview for Edit mode (E6j): one dropped on the window from Finder,
// Explorer or a file manager, and one on the OS clipboard. Tauri takes the OS's file drops before
// the webview sees them, and WebKitGTK sends no paste event outside a text field, so the main
// process reads each picture (src-tauri/src/pictures.rs) and keeps it for this window. The webview
// takes its bytes with `take_picture` and never learns the path.

import { bindingKey, isEditable, type KeyPlatform, type KeyPress, pressKey } from "@laminapdf/ui";
import type { DesktopShell } from "./engine/desktop-engine-client.ts";

/** A picture dropped on this window; the same name as src-tauri/src/pictures.rs's. */
export const PICTURE_EVENT = "open://picture";

/** What `PICTURE_EVENT` carries: the file's name and where it was dropped, in CSS pixels. */
export interface DroppedPicture {
  readonly name: string;
  readonly x: number;
  readonly y: number;
}

/** The picture the main process keeps for this window, as a file named `name`. */
export async function takePicture(shell: DesktopShell, name: string): Promise<File> {
  const bytes = await shell.invoke<ArrayBuffer>("take_picture");
  return new File([bytes], name);
}

/** The OS clipboard's picture, a copied picture file or a copied picture; undefined when it holds neither. */
export async function clipboardPicture(shell: DesktopShell): Promise<File | undefined> {
  const name = await shell.invoke<string | null>("clipboard_picture");
  return name === null ? undefined : takePicture(shell, name);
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
  /** Places `file`, dropped at `at`; answers false when it can't (Edit mode is off), and then the drop is refused. */
  place(file: File, at: { readonly clientX: number; readonly clientY: number }): boolean;
  /** Names files that didn't open. */
  refused(names: readonly string[]): void;
}

/** Takes each picture dropped on the window and hands it to `handlers`. Returns the unsubscribe. */
export function listenForPictures(shell: DesktopShell, handlers: PictureHandlers): Promise<() => void> {
  return shell.listen<DroppedPicture>(PICTURE_EVENT, (dropped) => {
    void takePicture(shell, dropped.name).then(
      (file) => {
        if (!handlers.place(file, { clientX: dropped.x, clientY: dropped.y })) handlers.refused([dropped.name]);
      },
      (error: unknown) => {
        console.warn("taking a dropped picture failed", error);
        handlers.refused([dropped.name]);
      },
    );
  });
}
