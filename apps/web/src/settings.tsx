// The app's look and its settings (R10, plan §5.5): the appearance is read from localStorage,
// applied to the document element, saved again on every change, and set before the first paint by
// public/appearance.js, which reads the same key. The View settings popover, the Settings dialog
// and the commands that open or change them.

import { storeAuthor, storedAuthor } from "@laminapdf/comment/author";
import {
  type Appearance,
  AppearanceSettings,
  appearanceSummary,
  applyAppearance,
  type CommandContext,
  type CommandId,
  isAccent,
  isPalette,
  isUiTheme,
  message,
  parseAppearance,
  SettingsDialog,
  SettingsRegistry,
  ShortcutsDialog,
  TextInput,
  usePhone,
  useSettingsSection,
  ViewSettingsButton,
} from "@laminapdf/ui";
import { type ReactNode, useEffect, useMemo, useRef, useState } from "react";
import type { PageAppearanceControls } from "./page-appearance.tsx";
import type { PageLayout } from "./page-layout.ts";

/** Where the appearance is kept; public/appearance.js reads the same key before the first paint. */
const APPEARANCE_KEY = "lamina.appearance";

/** The stored appearance, or the default where storage is blocked or holds nothing. */
function readAppearance(): Appearance {
  try {
    return parseAppearance(localStorage.getItem(APPEARANCE_KEY));
  } catch {
    return parseAppearance(null);
  }
}

function saveAppearance(appearance: Appearance): void {
  try {
    localStorage.setItem(APPEARANCE_KEY, JSON.stringify(appearance));
  } catch {
    // Storage blocked (a private window, a policy): the choice lasts until the tab closes.
  }
}

/** The settings' state, the commands' handlers and what the app renders for them. */
export interface Settings {
  readonly appearance: Appearance;
  readonly actions: Readonly<Partial<Record<CommandId, (args: unknown) => void>>>;
  /** The mode, palette and accent chosen now: the command palette ticks them among their commands' choices. */
  readonly checked: NonNullable<CommandContext["checked"]>;
  /** The top bar's View button with its popover. */
  readonly viewButton: ReactNode;
  /** The Settings and Keyboard shortcuts dialogs. */
  readonly dialogs: ReactNode;
  /** The Settings dialog's sections, which other parts of the app add to. */
  readonly registry: SettingsRegistry;
}

/** The choices in use now, by command, which the command palette and the menus tick. */
function useChecked(
  appearance: Appearance,
  pageAppearance: PageAppearanceControls["current"],
  pageLayout: PageLayout["current"],
): Settings["checked"] {
  const { theme, palette, accent } = appearance;
  return useMemo(
    () => ({
      "view.theme": theme,
      "view.palette": palette,
      "view.accent": accent,
      "view.page-appearance": pageAppearance,
      "view.page-layout": pageLayout,
    }),
    [theme, palette, accent, pageAppearance, pageLayout],
  );
}

/**
 * The appearance, the View settings popover (with `page`'s Page appearance section), View ▸ Page
 * layout (`layout`), the Settings dialog with its Appearance section and the Keyboard shortcuts
 * dialog, which offers `openPalette` when nothing matches.
 */
export function useSettings(openPalette: () => void, page: PageAppearanceControls, layout: PageLayout): Settings {
  const [appearance, setAppearance] = useState(readAppearance);
  const [viewOpen, setViewOpen] = useState(false);
  const [settingsOpen, setSettingsOpen] = useState(false);
  const [shortcutsOpen, setShortcutsOpen] = useState(false);
  const [registry] = useState(() => new SettingsRegistry());
  // A phone's top bar has no View button to anchor the popover: View settings opens Settings.
  const phone = useRef(false);
  phone.current = usePhone();
  useEffect(() => {
    applyAppearance(document.documentElement, appearance);
    saveAppearance(appearance);
  }, [appearance]);
  useSettingsSection(
    registry,
    "appearance",
    message("settings.appearance"),
    () => <AppearanceSettings appearance={appearance} onChange={setAppearance} />,
    { shows: [appearance], summary: () => appearanceSummary(appearance) },
  );
  useAuthorSection(registry);
  useSettingsSection(registry, "about", message("about.title"), About, {
    summary: () => message("about.summary", { version: __APP_VERSION__ }),
  });
  const actions = useMemo(
    () => ({
      "view.settings": () => (phone.current ? setSettingsOpen(true) : setViewOpen(true)),
      "app.settings": () => setSettingsOpen(true),
      "help.shortcuts": () => setShortcutsOpen(true),
      "view.theme": (theme: unknown) => {
        if (isUiTheme(theme)) setAppearance((a) => ({ ...a, theme }));
      },
      "view.palette": (palette: unknown) => {
        if (isPalette(palette)) setAppearance((a) => ({ ...a, palette }));
      },
      "view.accent": (accent: unknown) => {
        if (isAccent(accent)) setAppearance((a) => ({ ...a, accent }));
      },
      ...page.actions,
      ...layout.actions,
    }),
    [page.actions, layout.actions],
  );
  const viewButton = (
    <ViewSettingsButton
      appearance={appearance}
      onChange={setAppearance}
      isOpen={viewOpen}
      onOpenChange={setViewOpen}
      onMoreSettings={() => setSettingsOpen(true)}
      layout={layout.section}
      page={page.section}
    />
  );
  const dialogs = (
    <>
      <SettingsDialog registry={registry} isOpen={settingsOpen} onOpenChange={setSettingsOpen} />
      <ShortcutsDialog
        isOpen={shortcutsOpen}
        onOpenChange={setShortcutsOpen}
        singleKeys={appearance.singleKeys}
        onSingleKeysChange={(singleKeys) => setAppearance((a) => ({ ...a, singleKeys }))}
        onOpenPalette={openPalette}
      />
    </>
  );
  const checked = useChecked(appearance, page.current, layout.current);
  return { appearance, actions, checked, viewButton, dialogs, registry };
}

/** Settings › About: the reader's version and where its privacy promises are written down. */
function About(): ReactNode {
  return (
    <div className="paper-settings-fields">
      <p>{message("about.version", { version: __APP_VERSION__ })}</p>
      <p>{message("about.free")}</p>
      <p>
        <a href="https://laminapdf.com/privacy/" target="_blank" rel="noopener noreferrer">
          {message("about.privacy")}
        </a>
      </p>
    </div>
  );
}

/** Settings › Your name: the name comments carry (C04), asked the first time someone comments. */
function useAuthorSection(registry: SettingsRegistry): void {
  const [author, setAuthor] = useState(() => storedAuthor() ?? "");
  useSettingsSection(
    registry,
    "author",
    message("settings.author"),
    () => (
      <TextInput
        label={message("settings.author.field")}
        description={message("settings.author.help")}
        value={author}
        onChange={(name) => {
          setAuthor(name);
          storeAuthor(name);
        }}
      />
    ),
    { shows: [author], summary: () => (author.trim() === "" ? message("settings.author.none") : author) },
  );
}
