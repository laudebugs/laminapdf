// The Comment mode's toolbar (Paper C01, §7.24), under the top bar while Comment is the mode:
// Select · the markup button (Highlight, Underline, Strike or Caret, whichever was used last, with
// ▾ for the others) · Note · Text box ▾ · Draw ▾ (Ink and the shapes) · Stamp ▾ (C05: the stamp
// picker) · More ▾ (Attach file), then the colour and width the next mark takes while a creation
// tool is on, or the page's comment count while Select is; at the end, the comment stepper and
// the Comments panel toggle. Each tool is its command's view (useCommand), so it is disabled, and
// described by the reason, when the command can't run. Arrow keys move between the tools; Tab
// leaves the toolbar.

import type { IconName } from "@laminapdf/icons";
import { Icon } from "@laminapdf/icons/react";
import { type KeyboardEvent, type ReactNode, useEffect, useRef, useState } from "react";
import {
  Button as AriaButton,
  Menu as AriaMenu,
  Popover as AriaPopover,
  Header,
  MenuItem,
  MenuSection,
  MenuTrigger,
  Text,
} from "react-aria-components";
import { type CommandView, useCommand } from "../commands/react.js";
import { useDisabledReason } from "../components/disabled-reason.js";
import { Select } from "../components/field.js";
import { StableLabel } from "../components/stable-label.js";
import { Stepper, type StepperPlace } from "../components/stepper.js";
import { type Swatch, SwatchGroup } from "../components/swatches.js";
import { ToggleButton, ToolToggle } from "../components/toggle.js";
import { type LaterMessageId, laterCountMessage, laterMessage } from "../later-messages.js";
import { POPOVER_LAYER, Popover, PopoverTrigger } from "../overlays/popover.js";
import {
  type CommentColour,
  type CommentTool,
  isMarkup,
  LINE_WIDTHS,
  MARKUP_KINDS,
  type MarkupKind,
  SHAPE_ICONS,
  SHAPE_KINDS,
  type ShapeKind,
  TEXT_ICONS,
  TEXT_KINDS,
  type TextKind,
  TOOL_ICONS,
  textCommand,
  toolCommand,
} from "./commands.js";
import { type StampChoice, StampPicker, type StampPickerProps } from "./stamp-picker.js";

/** Props of `CommentToolbar`. */
export interface CommentToolbarProps {
  /** The tool on. */
  readonly tool: CommentTool;
  /** The shape Draw ▾'s shape items draw: the last one used. */
  readonly shape: ShapeKind;
  /** What Text box ▾ makes: the last text tool used. */
  readonly text: TextKind;
  /** What the markup button turns on: the last of Highlight, Underline, Strike and Caret used. */
  readonly markup?: MarkupKind;
  /** The selected comment's place among the file's comments, while the stepper's last move holds. */
  readonly place?: StepperPlace | undefined;
  /**
   * Told when the markup tools' menu opens and closes. Opening it moves focus into the menu, which
   * WebKit takes as the end of the page's text selection, the one the chosen markup marks.
   */
  readonly onMarkupMenu?: (open: boolean) => void;
  /** The colours the tool on offers (fill or line colours); none for Select. */
  readonly colours: readonly Swatch<CommentColour>[];
  /** The colour the next mark takes. */
  readonly colour: CommentColour | undefined;
  /** Sets the colour the next mark takes. */
  readonly onColour: (colour: CommentColour) => void;
  /** The line width the next mark takes, for a line tool; undefined for the others. */
  readonly width: number | undefined;
  /** Sets the line width the next mark takes. */
  readonly onWidth: (width: number) => void;
  /** The comments on the current page, shown while Select is on. */
  readonly count: number;
  /** The one-line hint for the tool on (C01's), which a polite live region says. */
  readonly hint: string;
  /** Whether the Comments panel is open: its toggle at the toolbar's end is pressed (C04). */
  readonly panelOpen?: boolean;
  /** What the stamp picker under Stamp ▾ offers (C05), and whether it is open; Stamp ▾ is left out without it. */
  readonly stamps?: StampPickerProps & {
    /** The picker is open. */
    readonly open: boolean;
    /** Stamp ▾, Escape or a choice asks to open or close the picker. */
    readonly onOpenChange: (open: boolean) => void;
  };
}

/** Why a command can't run, while it can't. */
function reasonOf(view: CommandView): string | undefined {
  return view.availability.state === "disabled" ? view.availability.reason : undefined;
}

/** One tool as a toggle, pressed while it is on. */
function Tool({ tool, on }: { tool: "select" | "note"; on: boolean }): ReactNode {
  const view = useCommand(toolCommand(tool));
  const reason = reasonOf(view);
  const why = useDisabledReason(reason);
  if (view.availability.state === "hidden") return null;
  return (
    <>
      <ToolToggle
        icon={TOOL_ICONS[tool]}
        isSelected={on}
        isDisabled={reason !== undefined}
        data-tool={tool}
        {...why.describedBy}
        onChange={() => view.run()}
      >
        {laterMessage(`comment.tool.${tool}` as LaterMessageId)}
      </ToolToggle>
      {why.note}
    </>
  );
}

/** A Draw ▾ item: Ink, or a shape. */
type DrawKind = "ink" | ShapeKind;

const drawName = (kind: DrawKind) =>
  kind === "ink" ? laterMessage("comment.tool.ink") : laterMessage(`comment.shape.${kind}`);
const drawIcon = (kind: DrawKind) => (kind === "ink" ? TOOL_ICONS.ink : SHAPE_ICONS[kind]);

/** One item of a tool menu: its icon and name, and its command's reason under the name while it can't run. */
function ToolItem({
  id,
  icon,
  name,
  reason,
}: {
  id: string;
  icon: IconName;
  name: string;
  reason: string | undefined;
}): ReactNode {
  return (
    <MenuItem id={id} textValue={name} isDisabled={reason !== undefined} className="paper-menu-item">
      <Icon name={icon} />
      <Text slot="label" className="paper-menu-label">
        {name}
      </Text>
      {reason === undefined ? null : (
        <Text slot="description" className="paper-menu-reason">
          {reason}
        </Text>
      )}
    </MenuItem>
  );
}

/**
 * Draw ▾: a menu of Ink and the shapes, its button pressed while one of them is on and then named
 * for it ("Draw: Arrow"); plain Draw otherwise. The shapes' hint sits under them.
 */
function Draw({ tool, shape }: { tool: CommentTool; shape: ShapeKind }): ReactNode {
  const ink = useCommand(toolCommand("ink"));
  const shapes = useCommand(toolCommand("shape"));
  const inkReason = reasonOf(ink);
  const shapesReason = reasonOf(shapes);
  // Off only when both are; the description then gives Ink's reason, which the shapes share.
  const why = useDisabledReason(inkReason !== undefined && shapesReason !== undefined ? inkReason : undefined);
  if (ink.availability.state === "hidden" && shapes.availability.state === "hidden") return null;
  const label = laterMessage("comment.draw");
  const shown: DrawKind | undefined = tool === "ink" ? "ink" : tool === "shape" ? shape : undefined;
  return (
    <MenuTrigger>
      {/* While nothing is on, the button keeps Ink's icon and tool: useOneTabStop finds it by data-tool. */}
      <AriaButton
        className="paper-tool-toggle"
        data-selected={shown !== undefined || undefined}
        data-tool={shown === undefined ? "ink" : tool}
        isDisabled={inkReason !== undefined && shapesReason !== undefined}
        aria-label={shown === undefined ? label : `${label}: ${drawName(shown)}`}
        {...why.describedBy}
      >
        <Icon name={drawIcon(shown ?? "ink")} size={16} />
        <span className="paper-toggle-label">
          <StableLabel>{label}</StableLabel>
        </span>
        <Icon name="chevron-down" size={16} />
      </AriaButton>
      {why.note}
      <AriaPopover className="paper-popover paper-menu-popover" placement="bottom start" style={POPOVER_LAYER}>
        <AriaMenu
          className="paper-menu"
          aria-label={laterMessage("comment.draws")}
          selectionMode="single"
          selectedKeys={shown === undefined ? [] : [shown]}
          onAction={(key) => (key === "ink" ? ink.run() : shapes.run(key as ShapeKind))}
        >
          <MenuSection>
            {(["ink", ...SHAPE_KINDS] as const).map((kind) => (
              <ToolItem
                key={kind}
                id={kind}
                icon={drawIcon(kind)}
                name={drawName(kind)}
                reason={kind === "ink" ? inkReason : shapesReason}
              />
            ))}
          </MenuSection>
          <MenuSection>
            <Header className="paper-menu-reason paper-comment-shapes-hint">
              {laterMessage("comment.shapes.hint")}
            </Header>
          </MenuSection>
        </AriaMenu>
      </AriaPopover>
    </MenuTrigger>
  );
}

/**
 * The markup button, a split tool button like Text box ▾: the toggle turns on the markup tool used
 * last and names it, and the chevron ("Choose a markup tool") opens the menu of all four.
 */
function MarkupTools({
  tool,
  kind,
  onMenu,
}: {
  tool: CommentTool;
  kind: MarkupKind;
  onMenu: ((open: boolean) => void) | undefined;
}): ReactNode {
  const views = {
    highlight: useCommand(toolCommand("highlight")),
    underline: useCommand(toolCommand("underline")),
    strike: useCommand(toolCommand("strike")),
    caret: useCommand(toolCommand("caret")),
  };
  const view = views[kind];
  const reason = reasonOf(view);
  const why = useDisabledReason(reason);
  if (view.availability.state === "hidden") return null;
  const on = isMarkup(tool);
  return (
    <div className="paper-comment-split" data-selected={on || undefined}>
      <ToolToggle
        icon={TOOL_ICONS[kind]}
        isSelected={on}
        isDisabled={reason !== undefined}
        data-tool={kind}
        {...why.describedBy}
        onChange={() => view.run()}
      >
        {laterMessage(`comment.tool.${kind}`)}
      </ToolToggle>
      {why.note}
      <MenuTrigger {...(onMenu === undefined ? {} : { onOpenChange: onMenu })}>
        {/* Not focused on a press, which in WebKit would end the text selection the markup marks. */}
        <AriaButton
          className="paper-tool-toggle paper-comment-split-menu"
          preventFocusOnPress
          data-selected={on || undefined}
          aria-label={laterMessage("comment.markups")}
        >
          <Icon name="chevron-down" size={16} />
        </AriaButton>
        <AriaPopover className="paper-popover paper-menu-popover" placement="bottom start" style={POPOVER_LAYER}>
          <AriaMenu
            className="paper-menu"
            aria-label={laterMessage("comment.markups")}
            selectionMode="single"
            selectedKeys={[kind]}
            onAction={(key) => views[key as MarkupKind].run()}
          >
            {MARKUP_KINDS.map((k) => (
              <ToolItem
                key={k}
                id={k}
                icon={TOOL_ICONS[k]}
                name={laterMessage(`comment.tool.${k}`)}
                reason={reasonOf(views[k])}
              />
            ))}
          </AriaMenu>
        </AriaPopover>
      </MenuTrigger>
    </div>
  );
}

/** More ▾: the tools used least, Attach file for now, its button pressed while one is on. */
function MoreTools({ on }: { on: boolean }): ReactNode {
  const attach = useCommand(toolCommand("attach"));
  if (attach.availability.state === "hidden") return null;
  return (
    <MenuTrigger>
      <AriaButton
        className="paper-tool-toggle"
        data-selected={on || undefined}
        data-tool="attach"
        aria-label={laterMessage("comment.more")}
      >
        <Icon name="more" size={16} />
      </AriaButton>
      <AriaPopover className="paper-popover paper-menu-popover" placement="bottom start" style={POPOVER_LAYER}>
        <AriaMenu className="paper-menu" aria-label={laterMessage("comment.more")} onAction={() => attach.run()}>
          <ToolItem
            id="attach"
            icon={TOOL_ICONS.attach}
            name={laterMessage("comment.tool.attach")}
            reason={reasonOf(attach)}
          />
        </AriaMenu>
      </AriaPopover>
    </MenuTrigger>
  );
}

/** Previous comment and Next comment, then the selected comment's place while the stepper's last move holds. */
function CommentStepper({ place }: { place: StepperPlace | undefined }): ReactNode {
  return (
    <Stepper
      label={laterMessage("comment.stepper")}
      previous={useCommand("comments.previous")}
      next={useCommand("comments.next")}
      text={
        place?.number === undefined
          ? undefined
          : laterMessage("comment.stepper.place", { number: place.number, total: place.total })
      }
    />
  );
}

/**
 * Text box ▾, a split tool button (C01, §7.24): the toggle turns on the last text tool used and
 * names it, and the chevron ("Choose a text tool") opens the menu of all three.
 */
function TextTools({ on, kind }: { on: boolean; kind: TextKind }): ReactNode {
  const view = useCommand(textCommand(kind));
  const callout = useCommand(textCommand("callout"));
  const typewriter = useCommand(textCommand("typewriter"));
  const box = useCommand(textCommand("textBox"));
  if (view.availability.state === "hidden") return null;
  const disabled = view.availability.state === "disabled";
  const views = { textBox: box, callout, typewriter };
  return (
    <div className="paper-comment-split" data-selected={on || undefined}>
      <ToolToggle
        icon={TEXT_ICONS[kind]}
        isSelected={on}
        isDisabled={disabled}
        data-tool="text"
        onChange={() => view.run()}
      >
        {laterMessage(`comment.text.${kind}`)}
      </ToolToggle>
      <MenuTrigger>
        {/* Not focused on a press, which in WebKit would end the text selection the markup marks. */}
        <AriaButton
          className="paper-tool-toggle paper-comment-split-menu"
          preventFocusOnPress
          data-selected={on || undefined}
          isDisabled={disabled}
          aria-label={laterMessage("comment.texts")}
        >
          <Icon name="chevron-down" size={16} />
        </AriaButton>
        <AriaPopover className="paper-popover paper-menu-popover" placement="bottom start" style={POPOVER_LAYER}>
          <AriaMenu
            className="paper-menu"
            aria-label={laterMessage("comment.texts")}
            selectionMode="single"
            selectedKeys={[kind]}
            onAction={(key) => views[key as TextKind].run()}
          >
            {TEXT_KINDS.map((k) => (
              <MenuItem key={k} id={k} textValue={laterMessage(`comment.text.${k}`)} className="paper-menu-item">
                <Icon name={TEXT_ICONS[k]} />
                <Text slot="label" className="paper-menu-label">
                  {laterMessage(`comment.text.${k}`)}
                </Text>
              </MenuItem>
            ))}
          </AriaMenu>
        </AriaPopover>
      </MenuTrigger>
    </div>
  );
}

/**
 * Stamp ▾ (C05): a tool button, pressed while a stamp rides the pointer, that opens the stamp
 * picker; choosing a stamp closes it.
 */
function Stamps({ on, picker }: { on: boolean; picker: NonNullable<CommentToolbarProps["stamps"]> }): ReactNode {
  const view = useCommand(toolCommand("stamp"));
  if (view.availability.state === "hidden") return null;
  const label = laterMessage("comment.tool.stamp");
  const { open, onOpenChange, ...content } = picker;
  const choose = (choice: StampChoice) => {
    onOpenChange(false);
    content.onChoose(choice);
  };
  return (
    <PopoverTrigger isOpen={open} onOpenChange={onOpenChange}>
      <AriaButton
        className="paper-tool-toggle"
        data-selected={on || undefined}
        data-tool="stamp"
        isDisabled={view.availability.state === "disabled"}
        aria-label={label}
      >
        <Icon name={TOOL_ICONS.stamp} size={16} />
        <span className="paper-toggle-label">
          <StableLabel>{label}</StableLabel>
        </span>
        <Icon name="chevron-down" size={16} />
      </AriaButton>
      <Popover aria-label={laterMessage("stamps.picker")}>
        <StampPicker {...content} onChoose={choose} />
      </Popover>
    </PopoverTrigger>
  );
}

/** The tools in `toolbar`, in order: the toggles that can be pressed now. */
function toolsIn(toolbar: Element): HTMLElement[] {
  return [...toolbar.querySelectorAll<HTMLElement>(".paper-tool-toggle:not([disabled])")];
}

/**
 * The arrow keys move between the tools, in the reading direction (← and → swap in a
 * right-to-left layout), and the focus takes the one tab stop with it, so Tab leaves the tools.
 */
function moveBetweenTools(event: KeyboardEvent<HTMLDivElement>): void {
  if (event.key !== "ArrowLeft" && event.key !== "ArrowRight") return;
  const tools = toolsIn(event.currentTarget.querySelector(".paper-comment-tools") ?? event.currentTarget);
  const at = tools.indexOf(document.activeElement as HTMLElement);
  if (at < 0) return;
  event.preventDefault();
  const rtl = getComputedStyle(event.currentTarget).direction === "rtl";
  const forward = (event.key === "ArrowRight") !== rtl;
  const next = tools[(at + (forward ? 1 : tools.length - 1)) % tools.length];
  for (const t of tools) t.tabIndex = t === next ? 0 : -1;
  next?.focus();
}

/** One tab stop among the tools: the tool on, or the first. */
function useOneTabStop(tool: CommentTool) {
  const ref = useRef<HTMLDivElement>(null);
  useEffect(() => {
    const tools = ref.current === null ? [] : toolsIn(ref.current);
    const on = tools.find((t) => t.dataset.tool === tool) ?? tools[0];
    for (const t of tools) t.tabIndex = t === on ? 0 : -1;
  });
  return ref;
}

/**
 * Text a polite live region says: the region mounts empty and takes its text after, so a screen
 * reader announces the first text too, and it changes only when the text does.
 */
function LiveText({ text, className }: { text: string; className: string }): ReactNode {
  const [shown, setShown] = useState("");
  useEffect(() => setShown(text), [text]);
  return (
    <span className={className} role="status">
      {shown}
    </span>
  );
}

/** The toolbar. */
export function CommentToolbar(props: CommentToolbarProps): ReactNode {
  const { tool, shape, text, colours, colour, width, count } = props;
  const creating = tool !== "select";
  const tools = useOneTabStop(tool);
  return (
    <div
      className="paper-comment-toolbar"
      role="toolbar"
      aria-label={laterMessage("comment.tools")}
      onKeyDown={moveBetweenTools}
    >
      <div className="paper-comment-tools" ref={tools}>
        <Tool tool="select" on={tool === "select"} />
        <MarkupTools tool={tool} kind={props.markup ?? "highlight"} onMenu={props.onMarkupMenu} />
        <Tool tool="note" on={tool === "note"} />
        <TextTools on={tool === "text"} kind={text} />
        <Draw tool={tool} shape={shape} />
        {props.stamps === undefined ? null : <Stamps on={tool === "stamp"} picker={props.stamps} />}
        <MoreTools on={tool === "attach"} />
      </div>
      <span className="paper-organise-divider" aria-hidden="true" />
      {creating && colours.length > 0 ? (
        <SwatchGroup
          label={laterMessage("comment.colour")}
          swatches={colours}
          value={colour ?? (colours[0]?.id as CommentColour)}
          onChange={props.onColour}
        />
      ) : null}
      {creating && width !== undefined ? (
        <div className="paper-comment-width">
          <Select
            label={laterMessage("comment.width")}
            options={LINE_WIDTHS.map((w) => ({
              value: String(w),
              label: laterMessage("comment.width.value", { width: w }),
            }))}
            value={String(width)}
            onChange={(value) => props.onWidth(Number(value))}
          />
        </div>
      ) : null}
      {creating ? null : (
        <LiveText
          className="paper-comment-count"
          text={laterCountMessage(count, {
            zero: "comment.count.none",
            one: "comment.count.one",
            many: "comment.count",
          })}
        />
      )}
      <LiveText className="paper-visually-hidden" text={props.hint} />
      <span className="paper-comment-toolbar-end">
        <CommentStepper place={props.place} />
        <PanelToggle open={props.panelOpen === true} />
      </span>
    </div>
  );
}

/** The Comments toggle at the toolbar's end: pressed while the panel is open (C04). */
function PanelToggle({ open }: { open: boolean }): ReactNode {
  const view = useCommand("comments.toggle-panel");
  if (view.availability.state === "hidden") return null;
  return (
    <span className="paper-comment-panel-toggle">
      {/* Icon alone, so the toolbar keeps to one row beside a tool's colours and width. */}
      <ToggleButton
        icon="comments-list"
        aria-label={laterMessage("comments.toggle")}
        isSelected={open}
        isDisabled={view.availability.state === "disabled"}
        onChange={() => view.run()}
      />
    </span>
  );
}
