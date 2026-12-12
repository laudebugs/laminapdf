// The top bar's zoom (§7.1): one menu button showing the percentage, so the bar fits one row.
// Its menu holds zoom in, zoom out, fit width, fit page, actual size and the presets. Every item
// runs a registered command (`view.zoom-in`, `view.fit-width`, `view.set-zoom` …), so its labels,
// shortcuts and limits are the palette's; zoom in and out are disabled at the ends of the range.

import type { IconName } from "@laminapdf/icons";
import { Icon } from "@laminapdf/icons/react";
import { type ReactNode, useMemo } from "react";
import { Button as AriaButton } from "react-aria-components";
import { commandEntry as entry } from "../commands/menu-entry.js";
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

/** A zoom menu item that runs a command of its own. */
type NamedZoomId = "zoom-in" | "zoom-out" | "fit-width" | "fit-page" | "actual-size";

/** A zoom menu item: a named one, or a preset's percentage. */
type ZoomId = NamedZoomId | `${number}`;

/** A preset's icon: smaller or larger than the page's actual size, or the actual size itself. */
function presetIcon(percent: number): IconName {
  if (percent < 100) return "zoom-out";
  return percent > 100 ? "zoom-in" : "single-page";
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
      entry("actual-size", actualSize, { icon: "single-page" }),
      ...ZOOM_PRESETS.map((p) =>
        entry(`${p}` as const, setZoom, { label: message("reader.zoom.percent", { percent: p }), icon: presetIcon(p) }),
      ),
    ],
    [zoomIn, zoomOut, fitWidth, fitPage, actualSize, setZoom],
  );
  // Each named item's command; any other id is a preset's percentage.
  const named: Record<NamedZoomId, CommandView> = {
    "zoom-in": zoomIn,
    "zoom-out": zoomOut,
    "fit-width": fitWidth,
    "fit-page": fitPage,
    "actual-size": actualSize,
  };
  const choose = (id: ZoomId) => {
    if (Object.hasOwn(named, id)) named[id as NamedZoomId].run();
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
