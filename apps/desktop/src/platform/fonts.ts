// The computer's fonts for Edit mode's font picker (E6h): the main process lists the faces in the
// OS's font folders (src-tauri/src/fonts.rs) and reads a face's bytes; the webview never learns a
// path.

import type { SystemFont, SystemFonts } from "@laminapdf/ui";
import type { DesktopShell } from "../engine/desktop-engine-client.ts";

/**
 * `Platform.fonts` over the main process. The list is asked for once; a failed ask is tried again
 * next time. `userAgent` names the OS: the webview's own agent by default.
 */
export function desktopFonts(shell: DesktopShell, userAgent = globalThis.navigator?.userAgent ?? ""): SystemFonts {
  let listed: Promise<readonly SystemFont[]> | undefined;
  return {
    computer: /Mac OS X|Macintosh/.test(userAgent) ? "mac" : /Windows/.test(userAgent) ? "pc" : "other",
    list() {
      if (listed === undefined) {
        const asked = shell.invoke<SystemFont[]>("system_fonts");
        listed = asked;
        asked.catch(() => {
          if (listed === asked) listed = undefined;
        });
      }
      return listed;
    },
    async read(id) {
      return new Uint8Array(await shell.invoke<ArrayBuffer>("system_font", { id }));
    },
  };
}
