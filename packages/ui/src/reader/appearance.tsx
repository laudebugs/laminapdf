// The app's look (R10, R11, UI/UX plan §5.5 and §6; design language §2.9): the mode, the palette, the accent and reduced
// motion, set as attributes on the root element so switching only swaps CSS custom properties (no
// re-render). The tokens read `data-theme` (the mode; none: match the device), `data-palette`
// (none: Paper) and `data-accent`; the shell's styles read `data-motion="reduce"` as they read
// `prefers-reduced-motion`. The page's own colours are the page appearance's, never these.

import { Icon } from "@laminapdf/icons/react";
import { PALETTES, THEMES } from "@laminapdf/tokens";
import type { ReactNode } from "react";
import { Radio as AriaRadio, RadioGroup as AriaRadioGroup, Label, Text } from "react-aria-components";
import { Radio, RadioGroup, Switch } from "../components/choice.js";
import { message } from "../messages.js";
import { suppressMotion } from "../motion.js";
import type { Swatch } from "../overlays/palette.js";
import { useMediaQuery } from "../state/hooks.js";

/**
 * The modes, which Settings shows as Mode and stores as `theme`: `system` follows the device's light
 * or dark. Before the palettes, `high-contrast` was a theme too; `parseAppearance` moves it.
 */
export const UI_THEMES = ["light", "dark", "system"] as const;
/** A mode: light, dark or the device's. */
export type UiTheme = (typeof UI_THEMES)[number];

/** Whether `value` is a known mode. */
export function isUiTheme(value: unknown): value is UiTheme {
  return UI_THEMES.includes(value as UiTheme);
}

/** The palettes (design language §2.9), each in light and dark. Paper is Lamina's own look. */
export const UI_PALETTES = ["paper", "plum", "amethyst", "forest", "high-contrast"] as const;
/** A palette. */
export type Palette = (typeof UI_PALETTES)[number];

/** Whether `value` is a known palette. */
export function isPalette(value: unknown): value is Palette {
  return UI_PALETTES.includes(value as Palette);
}

/** The accent colours (design language §2.8). */
export const ACCENTS = ["teal", "blue", "plum", "green"] as const;
/** An accent colour. */
export type Accent = (typeof ACCENTS)[number];

/** Whether `value` is a known accent colour. */
export function isAccent(value: unknown): value is Accent {
  return ACCENTS.includes(value as Accent);
}

/** Motion: the system's setting, or reduced whatever the system says. */
export const MOTIONS = ["system", "reduce"] as const;
/** A motion setting. */
export type Motion = (typeof MOTIONS)[number];

/** The app-wide look and the keyboard setting stored beside it. */
export interface Appearance {
  /** The mode: light, dark or the device's. */
  readonly theme: UiTheme;
  /** The palette: Paper, or one that brings its own accent. */
  readonly palette: Palette;
  /** Paper's accent; the other palettes bring their own. */
  readonly accent: Accent;
  readonly motion: Motion;
  /** Whether single-key shortcuts (Page Down, +, ?) are on (WCAG 2.1.4). */
  readonly singleKeys: boolean;
  /** Whether menu items show a line saying what they do (`MenuEntry.help`). */
  readonly menuDescriptions: boolean;
}

/**
 * The look before anyone chooses: the device's mode, Paper in teal, the system's motion, single keys
 * on, menus without descriptions.
 */
export const DEFAULT_APPEARANCE: Appearance = {
  theme: "system",
  palette: "paper",
  accent: "teal",
  motion: "system",
  singleKeys: true,
  menuDescriptions: false,
};

const oneOf = <T extends string>(values: readonly T[], value: unknown, fallback: T): T =>
  values.includes(value as T) ? (value as T) : fallback;

/**
 * An appearance from stored JSON; anything missing or unknown takes its default. A stored
 * `high-contrast` theme, from before the palettes, opens as the High contrast palette in the
 * device's mode.
 */
export function parseAppearance(stored: string | null): Appearance {
  let value: Record<string, unknown> = {};
  try {
    const parsed: unknown = stored === null ? {} : JSON.parse(stored);
    if (typeof parsed === "object" && parsed !== null) value = parsed as Record<string, unknown>;
  } catch {
    // A damaged entry is the default look.
  }
  const d = DEFAULT_APPEARANCE;
  const wasHighContrastTheme = value.theme === "high-contrast";
  return {
    theme: oneOf(UI_THEMES, value.theme, d.theme),
    palette: wasHighContrastTheme ? "high-contrast" : oneOf(UI_PALETTES, value.palette, d.palette),
    accent: oneOf(ACCENTS, value.accent, d.accent),
    motion: oneOf(MOTIONS, value.motion, d.motion),
    singleKeys: typeof value.singleKeys === "boolean" ? value.singleKeys : d.singleKeys,
    menuDescriptions: typeof value.menuDescriptions === "boolean" ? value.menuDescriptions : d.menuDescriptions,
  };
}

/**
 * What `appearance` is set to, in one line for a phone's list of Settings sections: the mode, the
 * palette, Paper's accent and single-key shortcuts ("Match this device · Paper · Green · Shortcuts
 * on"). The other palettes have no accent to choose.
 */
export function appearanceSummary(appearance: Appearance): string {
  const parts = [message(`appearance.theme.${appearance.theme}`), message(`appearance.palette.${appearance.palette}`)];
  if (appearance.palette === "paper") parts.push(message(`appearance.accent.${appearance.accent}`));
  parts.push(message(appearance.singleKeys ? "appearance.summary.shortcutsOn" : "appearance.summary.shortcutsOff"));
  return parts.join(" · ");
}

/** Sets `appearance` on `root` (the document element): what the tokens and styles read. */
export function applyAppearance(root: HTMLElement, appearance: Appearance): void {
  const theme = appearance.theme === "system" ? null : appearance.theme;
  const palette = appearance.palette === "paper" ? null : appearance.palette;
  const changesLook =
    root.getAttribute("data-theme") !== theme ||
    root.getAttribute("data-palette") !== palette ||
    root.getAttribute("data-accent") !== appearance.accent;
  if (changesLook) suppressMotion(root);
  setOrRemove(root, "data-theme", theme);
  setOrRemove(root, "data-palette", palette);
  root.setAttribute("data-accent", appearance.accent);
  if (appearance.motion === "reduce") root.setAttribute("data-motion", "reduce");
  else root.removeAttribute("data-motion");
}

function setOrRemove(element: HTMLElement, name: string, value: string | null): void {
  if (value === null) element.removeAttribute(name);
  else element.setAttribute(name, value);
}

/**
 * Shows the mode `mode` (`light`, `dark` or `system`; the stored look calls it a theme) on the
 * document element until the returned function puts back the mode it showed before. The command
 * palette previews its highlighted mode with it; choosing one sets the stored look, which
 * `applyAppearance` then writes over the preview.
 */
export function previewMode(mode: string): () => void {
  return previewAttribute("data-theme", mode === "system" ? null : mode);
}

/** As `previewMode`, for the palette `palette`. */
export function previewPalette(palette: string): () => void {
  return previewAttribute("data-palette", palette === "paper" ? null : palette);
}

/**
 * Sets attribute `name` on the document element to `value` (none when `null`) and returns the
 * function that puts its old value back; both changes skip the look's transition, as a preview
 * should follow the highlight at once.
 */
function previewAttribute(name: string, value: string | null): () => void {
  const root = document.documentElement;
  const before = root.getAttribute(name);
  suppressMotion(root);
  setOrRemove(root, name, value);
  return () => {
    suppressMotion(root);
    setOrRemove(root, name, before);
  };
}

/**
 * The palette `palette`'s ground and accent in the mode the document shows now: the swatch beside
 * it in the command palette. Paper's accent is the one chosen in Settings.
 */
export function paletteSwatch(palette: string): Swatch {
  const root = document.documentElement;
  const themeAttribute = root.getAttribute("data-theme");
  const prefersDark = window.matchMedia("(prefers-color-scheme: dark)").matches;
  const mode = themeAttribute === "dark" || (themeAttribute === null && prefersDark) ? "dark" : "light";
  if (palette !== "paper" && palette in PALETTES) {
    const colours = PALETTES[palette as keyof typeof PALETTES][mode];
    return { ground: colours.ground, accent: colours.accent };
  }
  const accentAttribute = root.getAttribute("data-accent");
  const accent = isAccent(accentAttribute) ? accentAttribute : "teal";
  return { ground: THEMES[mode][accent].ground, accent: THEMES[mode][accent].accent };
}

/** Props of the appearance controls. */
export interface AppearanceFieldsProps {
  /** The look the controls show. */
  readonly appearance: Appearance;
  /** Called with the whole new look when one control changes. */
  readonly onChange: (appearance: Appearance) => void;
}

/** Mode, palette and accent (R10's first sections): each choice applies at once. */
export function AppearanceFields({ appearance, onChange }: AppearanceFieldsProps): ReactNode {
  const dark = useMediaQuery("(prefers-color-scheme: dark)");
  return (
    <>
      <RadioGroup
        label={message("appearance.theme")}
        value={appearance.theme}
        onChange={(theme) => onChange({ ...appearance, theme: theme as UiTheme })}
        {...(appearance.theme === "system"
          ? { description: message(dark ? "appearance.theme.following.dark" : "appearance.theme.following.light") }
          : {})}
      >
        {UI_THEMES.map((theme) => (
          <Radio key={theme} value={theme}>
            {message(`appearance.theme.${theme}`)}
          </Radio>
        ))}
      </RadioGroup>
      <PaletteGroup
        value={appearance.palette}
        accent={appearance.accent}
        onChange={(palette) => onChange({ ...appearance, palette })}
      />
      <AccentGroup
        value={appearance.accent}
        palette={appearance.palette}
        onChange={(accent) => onChange({ ...appearance, accent })}
      />
    </>
  );
}

/**
 * The palette cards: radios named by their palette, each showing a small reader in that palette,
 * light and dark. Paper's previews take the chosen accent.
 */
function PaletteGroup(props: { value: Palette; accent: Accent; onChange: (palette: Palette) => void }): ReactNode {
  return (
    <AriaRadioGroup
      className="paper-radio-group paper-colour-palette-group"
      value={props.value}
      onChange={(palette) => props.onChange(palette as Palette)}
    >
      <Label className="paper-field-label">{message("appearance.palette")}</Label>
      <div className="paper-colour-palette-options">
        {UI_PALETTES.map((palette) => (
          <AriaRadio key={palette} value={palette} className="paper-colour-palette-card">
            <span className="paper-colour-palette-previews" aria-hidden="true">
              <PalettePreview palette={palette} mode="light" accent={props.accent} />
              <PalettePreview palette={palette} mode="dark" accent={props.accent} />
            </span>
            <span className="paper-colour-palette-name">
              {message(`appearance.palette.${palette}`)}
              {props.value === palette ? <Icon name="check" /> : null}
            </span>
          </AriaRadio>
        ))}
      </div>
      <Text slot="description" className="paper-field-help">
        {message("appearance.palette.help")}
      </Text>
    </AriaRadioGroup>
  );
}

/**
 * A reader in miniature, drawn in `palette`'s `mode`: top bar, rail, a page on the gutter and the
 * inspector. Its own `data-*` attributes give it that palette's tokens wherever it sits.
 */
function PalettePreview(props: { palette: Palette; mode: "light" | "dark"; accent: Accent }): ReactNode {
  // No data-palette is Paper: Paper's data-theme block declares every token, so it overrides a
  // palette the app's root has. The other palettes bring their own accent, so only Paper takes one.
  const attributes = props.palette === "paper" ? { "data-accent": props.accent } : { "data-palette": props.palette };
  return (
    <span className="paper-colour-palette-preview" data-theme={props.mode} {...attributes}>
      <span className="paper-colour-palette-preview-bar">
        <span className="paper-colour-palette-preview-line" />
        <span className="paper-colour-palette-preview-accent" />
      </span>
      <span className="paper-colour-palette-preview-rail" />
      <span className="paper-colour-palette-preview-gutter">
        <span className="paper-colour-palette-preview-page" />
      </span>
      <span className="paper-colour-palette-preview-inspector">
        <span className="paper-colour-palette-preview-line" />
        <span className="paper-colour-palette-preview-accent" />
      </span>
    </span>
  );
}

/** The accent swatches: radios named by their colour, each drawn in its own accent. Paper's only. */
function AccentGroup(props: { value: Accent; palette: Palette; onChange: (accent: Accent) => void }): ReactNode {
  const paletteHasOwnAccent = props.palette !== "paper";
  return (
    <AriaRadioGroup
      className="paper-radio-group paper-accent-group"
      orientation="horizontal"
      value={props.value}
      isDisabled={paletteHasOwnAccent}
      onChange={(accent) => props.onChange(accent as Accent)}
    >
      <Label className="paper-field-label">{message("appearance.accent")}</Label>
      <div className="paper-accent-options">
        {ACCENTS.map((accent) => (
          // The swatch carries its own accent, so it shows that colour in any theme.
          <AriaRadio
            key={accent}
            value={accent}
            className="paper-accent-swatch"
            data-accent={accent}
            aria-label={message(`appearance.accent.${accent}`)}
          >
            <span className="paper-accent-dot" aria-hidden="true">
              {props.value === accent ? <Icon name="check" /> : null}
            </span>
          </AriaRadio>
        ))}
        <span className="paper-accent-name" aria-hidden="true">
          {message(`appearance.accent.${props.value}`)}
        </span>
      </div>
      <Text slot="description" className="paper-field-help">
        {paletteHasOwnAccent
          ? message("appearance.accent.fromPalette", { palette: message(`appearance.palette.${props.palette}`) })
          : message("appearance.accent.help")}
      </Text>
    </AriaRadioGroup>
  );
}

/** Props of {@link MotionField}. */
export interface MotionFieldProps {
  /** The choice the field shows. */
  readonly value: Motion;
  /** Called with the new choice. */
  readonly onChange: (motion: Motion) => void;
}

/** Settings' Motion choice: the system's, or reduced whatever it says (the web reader and the desktop's). */
export function MotionField({ value, onChange }: MotionFieldProps): ReactNode {
  return (
    <RadioGroup
      label={message("appearance.motion")}
      value={value}
      description={message("appearance.motion.help")}
      onChange={(motion) => onChange(motion as Motion)}
    >
      {MOTIONS.map((motion) => (
        <Radio key={motion} value={motion}>
          {message(`appearance.motion.${motion}`)}
        </Radio>
      ))}
    </RadioGroup>
  );
}

/**
 * Settings' "Appearance and accessibility" section: mode, palette, accent, motion, single-key
 * shortcuts and descriptions in menus.
 */
export function AppearanceSettings({ appearance, onChange }: AppearanceFieldsProps): ReactNode {
  return (
    <div className="paper-settings-fields">
      <AppearanceFields appearance={appearance} onChange={onChange} />
      <MotionField value={appearance.motion} onChange={(motion) => onChange({ ...appearance, motion })} />
      <Switch isSelected={appearance.singleKeys} onChange={(singleKeys) => onChange({ ...appearance, singleKeys })}>
        {message("appearance.singleKeys")}
      </Switch>
      <Switch
        isSelected={appearance.menuDescriptions}
        onChange={(menuDescriptions) => onChange({ ...appearance, menuDescriptions })}
      >
        {message("appearance.menuDescriptions")}
      </Switch>
    </div>
  );
}
