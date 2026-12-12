// Popovers and menus (§7.26) on React Aria's popover: anchored to the button that opened them,
// portalled above whatever opened them (z-order `popover`), closed by Escape or a click outside,
// with focus back on the button.

import type { IconName } from "@laminapdf/icons";
import { Icon } from "@laminapdf/icons/react";
import { SPACE } from "@laminapdf/tokens";
import { type CSSProperties, createContext, type ReactNode, type RefObject, useContext, useId, useMemo } from "react";
import {
  Dialog as AriaDialog,
  Menu as AriaMenu,
  MenuTrigger as AriaMenuTrigger,
  Popover as AriaPopover,
  DialogTrigger,
  MenuItem,
  OverlayTriggerStateContext,
  type Placement,
  Separator,
  SubmenuTrigger,
  Text,
} from "react-aria-components";
import { type KeyPlatform, ShortcutChip, type ShortcutKeys } from "../components/shortcut-chip.js";
import { LayerScope } from "./layers.js";

/**
 * Pairs a button with the `Popover` after it: `<PopoverTrigger><Button>View</Button><Popover …/></PopoverTrigger>`.
 * The button gets `aria-expanded` and opens the popover on press.
 */
export const PopoverTrigger = DialogTrigger;

/** Pairs a button with the `Menu` after it, as the menu button pattern: `aria-haspopup`, `aria-expanded`, arrows open it. */
export const MenuTrigger = AriaMenuTrigger;

/** The gap between a button and the popover, menu or list it opens. */
export const POPOVER_OFFSET = SPACE["4"];

/**
 * React Aria writes an inline z-index of 100000 on every popover; an inline style of our own is
 * spread after it, so the z-order's popover layer wins.
 */
export const POPOVER_LAYER: CSSProperties = { zIndex: "var(--paper-z-popover)" };

/**
 * Puts the open popover on the layer stack, closing it through its trigger's state, or through
 * `close` for a popover opened from somewhere else (`PopoverAnchor`).
 */
export function PopoverLayer({ children, close }: { children: ReactNode; close?: () => void }): ReactNode {
  const state = useContext(OverlayTriggerStateContext);
  const dismiss = state === null ? close : () => state.close();
  return dismiss === undefined ? children : <LayerScope dismiss={dismiss}>{children}</LayerScope>;
}

/**
 * Where a popover opens when no button of its own opens it, as View settings opens from the top
 * bar's More menu: the element it sits against, and its open state.
 */
interface PopoverAnchor {
  /** The element the popover sits against. Closed, it gives the focus back to where it was when it opened. */
  readonly ref: RefObject<Element | null>;
  /** Whether the popover is open. */
  readonly isOpen: boolean;
  /** Called when Escape or a click outside closes it. */
  readonly onOpenChange: (open: boolean) => void;
}

/** Props of `Popover`. */
export interface PopoverProps {
  /** The popover's name: it is a dialog, so assistive technology announces it. */
  "aria-label": string;
  /** Its content: pickers, settings, a short form. */
  children: ReactNode;
  /** Where it sits against its button; below and at the start edge when left out. */
  placement?: Placement;
  /** Where it opens outside a `PopoverTrigger`; left out, its trigger's button opens it. */
  anchor?: PopoverAnchor;
}

/**
 * A popover dialog anchored to the button of its `PopoverTrigger`. As React Aria's popovers are,
 * it is modal while open: the page behind is hidden from assistive technology and holds still,
 * and a click outside closes it.
 */
export function Popover({
  "aria-label": label,
  children,
  placement = "bottom start",
  anchor,
}: PopoverProps): ReactNode {
  // Opened from elsewhere, the popover takes its place and open state from `anchor`, and closes
  // through it; inside a PopoverTrigger, both come from the trigger.
  const anchored =
    anchor === undefined
      ? { popover: {}, layer: {} }
      : {
          popover: { triggerRef: anchor.ref, isOpen: anchor.isOpen, onOpenChange: anchor.onOpenChange },
          layer: { close: () => anchor.onOpenChange(false) },
        };
  return (
    <AriaPopover
      className="paper-popover"
      placement={placement}
      offset={POPOVER_OFFSET}
      style={POPOVER_LAYER}
      {...anchored.popover}
    >
      <PopoverLayer {...anchored.layer}>
        <AriaDialog className="paper-popover-dialog" aria-label={label}>
          {children}
        </AriaDialog>
      </PopoverLayer>
    </AriaPopover>
  );
}

/** One menu item. */
export interface MenuEntry<Id extends string> {
  /** Its id, passed to `onAction`. */
  id: Id;
  /** The visible label, which is also its name and its typeahead text. */
  label: string;
  /** The 16 px icon before the label. Every item has one (design language §7.26), so the type requires it. */
  icon: IconName;
  /** Its shortcut, shown as a chip at the end. */
  shortcut?: ShortcutKeys;
  /** Whether it can't be chosen now. Give `disabledReason` so people know why. */
  isDisabled?: boolean;
  /** Why it is disabled, shown under the label. */
  disabledReason?: string;
  /** A line under the label, such as a tab's page; `disabledReason` takes its place while disabled. */
  description?: string;
  /**
   * The item's description in menus: what it does, in one line under the label, shown only while
   * Settings › Appearance › Show descriptions in menus is on (`MenuHelpShown`); `description` (a
   * subline such as a tab's page) and `disabledReason` win.
   */
  help?: string;
  /** A destructive action: shown in the danger colour. Put it last. */
  isDestructive?: boolean;
}

/** A hairline between two groups of a menu's items. */
export interface MenuSeparator {
  readonly kind: "separator";
}

/** The one separator every menu shares. */
export const MENU_SEPARATOR: MenuSeparator = { kind: "separator" };

/** An item that opens a menu of its own to the side, marked with a chevron (▸). */
export interface Submenu<Id extends string> {
  readonly kind: "submenu";
  /** Its key among the menu's items; never passed to `onAction`. */
  readonly id: string;
  readonly label: string;
  /** Its icon, which every menu item has (design language §7.26). */
  readonly icon: IconName;
  /** The submenu's items, in order. */
  readonly items: readonly MenuNode<Id>[];
}

/** What a menu holds: items, separators between groups of them, and submenus. */
export type MenuNode<Id extends string> = MenuEntry<Id> | MenuSeparator | Submenu<Id>;

/** Whether `node` is an item rather than a separator or a submenu. */
export function isMenuEntry<Id extends string>(node: MenuNode<Id>): node is MenuEntry<Id> {
  return !("kind" in node);
}

/** Whether `node` is a separator. */
function isSeparator<Id extends string>(node: MenuNode<Id> | undefined): node is MenuSeparator {
  return node !== undefined && "kind" in node && node.kind === "separator";
}

/** Whether `node` is a submenu. */
function isSubmenu<Id extends string>(node: MenuNode<Id>): node is Submenu<Id> {
  return "kind" in node && node.kind === "submenu";
}

/**
 * `nodes` ready to draw: submenus left with no items are dropped, and so are separators at either
 * end or next to another, so a menu whose items come and go never shows a stray hairline. A
 * submenu's own items are tidied too.
 */
export function tidyMenu<Id extends string>(nodes: readonly MenuNode<Id>[]): MenuNode<Id>[] {
  const kept: MenuNode<Id>[] = [];
  for (const node of nodes) {
    const tidied = isSubmenu(node) ? { ...node, items: tidyMenu(node.items) } : node;
    const isEmptySubmenu = isSubmenu(tidied) && tidied.items.length === 0;
    const isStraySeparator = isSeparator(tidied) && (kept.length === 0 || isSeparator(kept.at(-1)));
    if (!isEmptySubmenu && !isStraySeparator) kept.push(tidied);
  }
  if (isSeparator(kept.at(-1))) kept.pop();
  return kept;
}

/**
 * A separator's React key: the id of the item or submenu before it, so the key stays put as items
 * around it come and go; its place, in a menu `tidyMenu` hasn't tidied, where nothing is before it.
 */
export function separatorKey<Id extends string>(nodes: readonly MenuNode<Id>[], at: number): string {
  const before = nodes[at - 1];
  return `separator-after-${before === undefined || isSeparator(before) ? at : before.id}`;
}

/**
 * Whether menu items show their `help` line: Settings › Appearance › Show descriptions in menus.
 * The app provides it around everything that opens a menu; off when left out.
 */
export const MenuHelpShown = createContext(false);

/** Props of `Menu`. */
export interface MenuProps<Id extends string> {
  /** The menu's name, usually its button's. */
  "aria-label": string;
  /** The items, in order, with separators between groups and submenus for the rarer ones. */
  items: readonly MenuNode<Id>[];
  /** Called with the chosen item's id; the menu then closes. */
  onAction: (id: Id) => void;
  /** How shortcut chips are written: the platform the app runs on. */
  platform: KeyPlatform;
  /** Where it sits against its button; below and at the start edge when left out. */
  placement?: Placement;
  /** A line of help under the menu, outside `role="menu"` and linked to it with `aria-describedby`. */
  note?: string;
}

/** One entry of a menu: its icon, label, shortcut chip and the line under it; `Menu` and the phone's More sheet share it. */
export function menuItem<Id extends string>(item: MenuEntry<Id>, platform: KeyPlatform): ReactNode {
  return (
    <MenuItem
      key={item.id}
      id={item.id}
      textValue={item.label}
      className="paper-menu-item"
      isDisabled={item.isDisabled === true}
      data-destructive={item.isDestructive === true || undefined}
    >
      {item.icon === undefined ? <span className="paper-menu-icon" /> : <Icon name={item.icon} />}
      <Text slot="label" className="paper-menu-label">
        {item.label}
      </Text>
      {/* The chip is React Aria's Keyboard, which a menu item links with aria-describedby. */}
      {item.shortcut === undefined ? null : <ShortcutChip keys={item.shortcut} platform={platform} />}
      <ItemLine item={item} />
    </MenuItem>
  );
}

/** The line under an item's label: why it is disabled, its description, or its help while help is shown. */
function ItemLine({ item }: { item: MenuEntry<string> }): ReactNode {
  const helpShown = useContext(MenuHelpShown);
  const line = item.disabledReason ?? item.description;
  if (line !== undefined) {
    return (
      <Text slot="description" className="paper-menu-reason">
        {line}
      </Text>
    );
  }
  if (!helpShown || item.help === undefined) return null;
  // A help line of its own class: a menu that shows one takes the wider width (popover.css).
  return (
    <Text slot="description" className="paper-menu-reason paper-menu-help">
      {item.help}
    </Text>
  );
}

/**
 * `nodes` as a menu's children: items, `Separator`s, and submenus that open to the side, each its
 * own menu in a popover. `onAction` is given to every submenu, so an item chosen at any depth runs.
 */
function menuNodes<Id extends string>(
  nodes: readonly MenuNode<Id>[],
  platform: KeyPlatform,
  onAction: (id: Id) => void,
): ReactNode[] {
  // Tidied once at the top: tidyMenu tidies the submenus' items with it.
  return drawTidied(tidyMenu(nodes), platform, onAction);
}

/** `menuNodes` for nodes `tidyMenu` has already tidied. */
function drawTidied<Id extends string>(
  tidied: readonly MenuNode<Id>[],
  platform: KeyPlatform,
  onAction: (id: Id) => void,
): ReactNode[] {
  return tidied.map((node, at) => {
    if (isMenuEntry(node)) return menuItem(node, platform);
    if (node.kind === "separator") return <Separator key={separatorKey(tidied, at)} className="paper-menu-separator" />;
    return (
      <SubmenuTrigger key={node.id}>
        <MenuItem id={node.id} textValue={node.label} className="paper-menu-item paper-submenu-item">
          <Icon name={node.icon} />
          <Text slot="label" className="paper-menu-label">
            {node.label}
          </Text>
          <Icon name="chevron-right" />
        </MenuItem>
        <AriaPopover className="paper-popover paper-menu-popover" style={POPOVER_LAYER}>
          <AriaMenu className="paper-menu" aria-label={node.label} onAction={(key) => onAction(key as Id)}>
            {drawTidied(node.items, platform, onAction)}
          </AriaMenu>
        </AriaPopover>
      </SubmenuTrigger>
    );
  });
}

/** A menu in a popover, opened by the button of its `MenuTrigger`. Arrows move, letters jump, Escape closes. */
export function Menu<Id extends string>({
  "aria-label": label,
  items,
  onAction,
  platform,
  placement = "bottom start",
  note,
}: MenuProps<Id>): ReactNode {
  const noteId = useId();
  return (
    <AriaPopover
      className="paper-popover paper-menu-popover"
      placement={placement}
      offset={POPOVER_OFFSET}
      style={POPOVER_LAYER}
    >
      <PopoverLayer>
        <AriaMenu
          className="paper-menu"
          aria-label={label}
          {...(note === undefined ? {} : { "aria-describedby": noteId })}
          onAction={(key) => onAction(key as Id)}
        >
          {menuNodes(items, platform, onAction)}
        </AriaMenu>
        {note === undefined ? null : (
          <p id={noteId} className="paper-menu-note">
            {note}
          </p>
        )}
      </PopoverLayer>
    </AriaPopover>
  );
}

/** Props of `AnchoredMenu`. */
export interface AnchoredMenuProps<Id extends string> {
  /** The element the menu opens at: what was right-clicked, or had the focus at Shift+F10. */
  readonly at: HTMLElement | null;
  /** Whether it is open. */
  readonly open: boolean;
  /** Called when it closes: an item chosen, Escape, or a click outside. */
  readonly onClose: () => void;
  /** Its name. */
  readonly "aria-label": string;
  readonly items: readonly MenuEntry<Id>[];
  /** Called with the chosen item's id, after the menu closes. */
  readonly onAction: (id: Id) => void;
  readonly platform: KeyPlatform;
}

/**
 * A context menu at an element (a right-click or Shift+F10 opens it): no button of its own, its
 * first item focused, closed by choosing, Escape or a click outside.
 */
export function AnchoredMenu<Id extends string>(props: AnchoredMenuProps<Id>): ReactNode {
  const { at, onClose } = props;
  const trigger = useMemo(() => ({ current: at }), [at]);
  return (
    <AriaPopover
      isOpen={props.open}
      onOpenChange={(open) => {
        if (!open) onClose();
      }}
      triggerRef={trigger}
      placement="bottom start"
      className="paper-popover paper-menu-popover"
      style={POPOVER_LAYER}
    >
      <LayerScope dismiss={onClose}>
        <AriaMenu
          autoFocus="first"
          className="paper-menu"
          aria-label={props["aria-label"]}
          items={props.items}
          disabledKeys={props.items.filter((i) => i.isDisabled === true).map((i) => i.id)}
          onAction={(key) => {
            onClose();
            props.onAction(key as Id);
          }}
        >
          {(item) => menuItem(item, props.platform)}
        </AriaMenu>
      </LayerScope>
    </AriaPopover>
  );
}
