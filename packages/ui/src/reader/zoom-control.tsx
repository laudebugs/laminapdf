// The top bar's zoom (§7.1): one menu button showing the percentage, so the bar fits one row (U8a).
// Its menu holds zoom in, zoom out, fit width, fit page, actual size and the presets. Every item
// runs a registered command (`view.zoom-in`, `view.fit-width`, `view.set-zoom` …), so its labels,
// shortcuts and limits are the palette's; zoom in and out are disabled at the ends of the range.

import { Icon } from "@laminapdf/icons/react";
import { type ReactNode, useMemo } from "react";
import { Button as AriaButton } from "react-aria-components";
import { type CommandView, useCommand } from "../commands/react.js";
import type { KeyPlatform } from "../components/shortcut-chip.js";
import { message } from "../messages.js";
import { Menu, type MenuEntry, MenuTrigger } from "../overlays/popover.js";
import { useStoreState } from "../state/hooks.js";
import { type ViewerControls, ZOOM_PRESETS } from "./viewer-controls.js";

/** Props of `ZoomControl`. */
export interface ZoomControlProps {
  /** The viewer, whose zoom the percentage shows: the commands' context's viewer, which the buttons drive. */
  viewer: ViewerControls;
  /** How shortcut chips are written. */
  keys: KeyPlatform;
}

type ZoomId = "zoom-in" | "zoom-out" | "fit-width" | "fit-page" | "actual-size" | `${number}`;

/** A command as a menu entry: its title and chip, disabled with its reason when it can't run. */
function entry<Id extends string>(id: Id, command: CommandView, extra: Partial<MenuEntry<Id>> = {}): MenuEntry<Id> {
  const a = command.availability;
  return {
    id,
    label: command.title,
    ...(command.shortcut === undefined ? {} : { shortcut: command.shortcut }),
    ...(a.state === "disabled" ? { isDisabled: true, disabledReason: a.reason } : {}),
    ...extra,
  };
}

/** The percentage, a button whose menu zooms. */
export function ZoomControl({ viewer, keys }: ZoomControlProps): ReactNode {
  const percent = Math.round(useStoreState(viewer, (state) => state.percent));
  const zoomOut = useCommand("view.zoom-out");
  const zoomIn = useCommand("view.zoom-in");
  const fitWidth = useCommand("view.fit-width");
  const fitPage = useCommand("view.fit-page");
  const actualSize = useCommand("view.actual-size");
  const setZoom = useCommand("view.set-zoom");
  const entries = useMemo(
    (): MenuEntry<ZoomId>[] => [
      entry("zoom-in", zoomIn, { icon: "zoom-in" }),
      entry("zoom-out", zoomOut, { icon: "zoom-out" }),
      entry("fit-width", fitWidth, { icon: "fit-width" }),
      entry("fit-page", fitPage, { icon: "fit-page" }),
      entry("actual-size", actualSize),
      ...ZOOM_PRESETS.map((p) =>
        entry(`${p}` as const, setZoom, { label: message("reader.zoom.percent", { percent: p }) }),
      ),
    ],
    [zoomIn, zoomOut, fitWidth, fitPage, actualSize, setZoom],
  );
  const choose = (id: ZoomId) => {
    if (id === "zoom-in") zoomIn.run();
    else if (id === "zoom-out") zoomOut.run();
    else if (id === "fit-width") fitWidth.run();
    else if (id === "fit-page") fitPage.run();
    else if (id === "actual-size") actualSize.run();
    else setZoom.run(Number(id));
  };
  return (
    <MenuTrigger>
      <AriaButton className="paper-zoom-percent" aria-label={message("reader.zoom.current", { percent })}>
        {message("reader.zoom.percent", { percent })}
        <Icon name="chevron-down" />
      </AriaButton>
      <Menu aria-label={message("reader.zoom")} items={entries} onAction={choose} platform={keys} />
    </MenuTrigger>
  );
}
