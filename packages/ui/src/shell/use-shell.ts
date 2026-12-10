// The shell's state for one window: a `ShellLayout` over the platform's storage, read back once
// mounted and written before the page is hidden, and the modes with Read registered, each switch
// of mode cross-fading the mode's row and the inspector. Leaving Read clears the selection it made.

import { useEffect, useState } from "react";
import { message } from "../messages.js";
import type { PlatformStorage } from "../platform/types.js";
import { switchView } from "../view-switch.js";
import { ShellLayout } from "./layout.js";
import { ModeRegistry } from "./modes.js";

/** The layout and the modes, made once for the component's life. */
export function useShell(storage: PlatformStorage): { readonly layout: ShellLayout; readonly modes: ModeRegistry } {
  const [shell] = useState(() => {
    const layout = new ShellLayout(storage);
    const modes = new ModeRegistry((change) => switchView(change, "mode"));
    modes.register({
      id: "read",
      title: message("command.mode.read"),
      label: message("mode.read"),
      icon: "reader",
      leave: () => layout.deselect(),
    });
    return { layout, modes };
  });
  useEffect(() => {
    void shell.layout.load();
    const flush = () => shell.layout.flush();
    addEventListener("pagehide", flush);
    return () => {
      removeEventListener("pagehide", flush);
      flush();
    };
  }, [shell]);
  return shell;
}
