// Edit mode's toolbar for adding content (Paper A01, §7.24), under the top bar while Edit is the
// mode, as a task strip: what has changed so far ("2 edits on page 9") and Review edits, then
// Select · Edit text · Add text · Image · Shape ▾ · Page marks ▾ · Tools ▾, and at the end, after a
// divider, Redact · Protect. The hint for the tool on hangs under the row, over the page. Each tool
// is its command's view (useCommand), so it is disabled, with the reason, when the command can't
// run.
// Shape ▾ is a split tool button: the toggle turns on the last shape used, and the chevron opens
// the menu of the four.

import type { IconName } from "@laminapdf/icons";
import { Icon } from "@laminapdf/icons/react";
import type { ReactNode } from "react";
import {
  Button as AriaButton,
  Menu as AriaMenu,
  Popover as AriaPopover,
  MenuItem,
  MenuSection,
  MenuTrigger,
  Text,
  Toolbar,
} from "react-aria-components";
import { commandEntry } from "../commands/menu-entry.js";
import { type CommandView, useCommand } from "../commands/react.js";
import type { CommandId } from "../commands/types.js";
import { useDisabledReason } from "../components/disabled-reason.js";
import { ToolToggle } from "../components/toggle.js";
import { laterMessage } from "../later-messages.js";
import { MENU_SEPARATOR, Menu, type MenuNode, POPOVER_LAYER } from "../overlays/popover.js";
import {
  CONTENT_SHAPE_ICONS,
  CONTENT_SHAPES,
  CONTENT_TOOL_ICONS,
  type ContentShape,
  type ContentTool,
  contentToolCommand,
} from "./commands.js";
import type { EditsSummary } from "./edits-summary.js";

/** Props of `ContentToolbar`. */
export interface ContentToolbarProps {
  /** The tool on. */
  readonly tool: ContentTool;
  /** The shape Shape ▾ draws. */
  readonly shape: ContentShape;
  /** The one-line hint for the tool on, which a polite live region says. */
  readonly hint: string;
  /** What has changed so far, from `editsSummary`; left out, the row starts with the tools. */
  readonly summary?: EditsSummary;
}

/** One of the three plain tools as a toggle, pressed while it is on. */
function Tool({ tool, on }: { tool: Exclude<ContentTool, "shape">; on: boolean }): ReactNode {
  const view = useCommand(contentToolCommand(tool));
  if (view.availability.state === "hidden") return null;
  const reason = view.availability.state === "disabled" ? view.availability.reason : undefined;
  return (
    <ToolToggle
      icon={CONTENT_TOOL_ICONS[tool]}
      isSelected={on}
      isDisabled={reason !== undefined}
      data-tool={tool}
      {...(reason === undefined ? {} : { "aria-description": reason })}
      onChange={() => view.run()}
    >
      {laterMessage(`content.tool.${tool}`)}
    </ToolToggle>
  );
}

/** Shape ▾: the toggle for the last shape, and a chevron ("Choose shape") that opens the four. */
function Shapes({ on, shape }: { on: boolean; shape: ContentShape }): ReactNode {
  const view = useCommand(contentToolCommand("shape"));
  if (view.availability.state === "hidden") return null;
  const disabled = view.availability.state === "disabled";
  const reason = view.availability.state === "disabled" ? view.availability.reason : undefined;
  return (
    <div className="paper-comment-split" data-selected={on || undefined}>
      <ToolToggle
        icon={CONTENT_SHAPE_ICONS[shape]}
        isSelected={on}
        isDisabled={disabled}
        data-tool="shape"
        {...(reason === undefined ? {} : { "aria-description": reason })}
        onChange={() => view.run()}
      >
        {laterMessage("content.tool.shape")}
      </ToolToggle>
      <MenuTrigger>
        <AriaButton
          className="paper-tool-toggle paper-comment-split-menu"
          data-selected={on || undefined}
          isDisabled={disabled}
          aria-label={laterMessage("content.shapes")}
          {...(reason === undefined ? {} : { "aria-description": reason })}
        >
          <Icon name="chevron-down" size={16} />
        </AriaButton>
        <AriaPopover className="paper-popover paper-menu-popover" placement="bottom start" style={POPOVER_LAYER}>
          <AriaMenu
            className="paper-menu"
            aria-label={laterMessage("content.shapes")}
            selectionMode="single"
            selectedKeys={[shape]}
            onAction={(key) => view.run(key as ContentShape)}
          >
            <MenuSection>
              {CONTENT_SHAPES.map((kind) => (
                <MenuItem
                  key={kind}
                  id={kind}
                  textValue={laterMessage(`content.shape.${kind}`)}
                  className="paper-menu-item"
                >
                  <Icon name={CONTENT_SHAPE_ICONS[kind]} />
                  <Text slot="label" className="paper-menu-label">
                    {laterMessage(`content.shape.${kind}`)}
                  </Text>
                </MenuItem>
              ))}
            </MenuSection>
          </AriaMenu>
        </AriaPopover>
      </MenuTrigger>
    </div>
  );
}

/**
 * The page marks commands the menu lists, with the words and icon each shows and what it does;
 * `startsGroup` puts a separator before Manage page marks…, which opens the marks already on the
 * pages rather than adding one.
 */
const PAGE_MARKS_MENU = [
  {
    id: "edit.add-watermark",
    label: "pagemarks.menu.watermark",
    icon: "stamp",
    help: "pagemarks.menu.watermark.help",
    startsGroup: false,
  },
  {
    id: "edit.add-header-footer",
    label: "pagemarks.menu.headerFooter",
    icon: "header-footer",
    help: "pagemarks.menu.headerFooter.help",
    startsGroup: false,
  },
  {
    id: "edit.add-bates",
    label: "pagemarks.menu.bates",
    icon: "bates-numbers",
    help: "pagemarks.menu.bates.help",
    startsGroup: false,
  },
  {
    id: "edit.manage-page-marks",
    label: "pagemarks.menu.manage",
    icon: "settings",
    help: "pagemarks.menu.manage.help",
    startsGroup: true,
  },
] as const satisfies readonly { id: CommandId; label: string; icon: IconName; help: string; startsGroup: boolean }[];

/**
 * Page marks ▾: Watermark…, Header & footer… and Bates numbers…, which add a mark, then after a
 * separator Manage page marks…; each is its command's view.
 */
function PageMarksMenu(): ReactNode {
  const views = [
    useCommand(PAGE_MARKS_MENU[0].id),
    useCommand(PAGE_MARKS_MENU[1].id),
    useCommand(PAGE_MARKS_MENU[2].id),
    useCommand(PAGE_MARKS_MENU[3].id),
  ];
  // Each mark with its command's view, by its place in the table, which is also its menu id.
  const shown = PAGE_MARKS_MENU.flatMap((mark, at) => {
    const view = views[at];
    return view === undefined || view.availability.state === "hidden" ? [] : [{ mark, view, at }];
  });
  if (shown.length === 0) return null;
  // The menu is off only when every command in it is, and says the first one's reason.
  const reasons = shown.flatMap(({ view }) =>
    view.availability.state === "disabled" ? [view.availability.reason] : [],
  );
  const reason = reasons.length === shown.length ? reasons[0] : undefined;
  const items = shown.flatMap(({ mark, view, at }): MenuNode<string>[] => {
    const words = { label: laterMessage(mark.label), icon: mark.icon, help: laterMessage(mark.help) };
    const entry = commandEntry(String(at), view, words);
    return mark.startsGroup ? [MENU_SEPARATOR, entry] : [entry];
  });
  return (
    <MenuTrigger>
      <AriaButton
        className="paper-tool-toggle paper-marks-menu-button"
        isDisabled={reason !== undefined}
        {...(reason === undefined ? {} : { "aria-description": reason })}
      >
        <Icon name="page-marks" size={16} />
        <span>{laterMessage("pagemarks.menu")}</span>
        <Icon name="chevron-down" size={16} />
      </AriaButton>
      <Menu
        aria-label={laterMessage("pagemarks.menu")}
        items={items}
        onAction={(key) => views[Number(key)]?.run()}
        // None of them has a shortcut, so how chips are written doesn't matter.
        platform="other"
      />
    </MenuTrigger>
  );
}

/**
 * A command's button on the toolbar, visible rather than in Tools ▾ (design language decision 3):
 * Redact (G08), which opens Redact mode, and Protect (G06), which opens Protect document….
 */
function CommandButton({ id, icon, label }: { id: CommandId; icon: IconName; label: string }): ReactNode {
  const view = useCommand(id);
  if (view.availability.state === "hidden") return null;
  const reason = view.availability.state === "disabled" ? view.availability.reason : undefined;
  return (
    <AriaButton
      className="paper-tool-toggle paper-protect-button"
      isDisabled={reason !== undefined}
      {...(reason === undefined ? {} : { "aria-description": reason })}
      onPress={() => view.run()}
    >
      <Icon name={icon} size={16} />
      <span>{label}</span>
    </AriaButton>
  );
}

/** Tools ▾: the tools of other modes that start from Edit; Form design for now. Out of view when none is registered. */
function ToolsMenu(): ReactNode {
  const view = useCommand("form-design.open");
  if (view.availability.state === "hidden") return null;
  const reason = view.availability.state === "disabled" ? view.availability.reason : undefined;
  return (
    <MenuTrigger>
      <AriaButton
        className="paper-tool-toggle paper-tools-menu-button"
        isDisabled={reason !== undefined}
        {...(reason === undefined ? {} : { "aria-description": reason })}
      >
        <span>{laterMessage("content.tools")}</span>
        <Icon name="chevron-down" size={16} />
      </AriaButton>
      <AriaPopover className="paper-popover paper-menu-popover" placement="bottom start" style={POPOVER_LAYER}>
        <AriaMenu className="paper-menu" aria-label={laterMessage("content.tools")} onAction={() => view.run()}>
          <MenuItem id="form-design" textValue={view.title} className="paper-menu-item">
            <Icon name="text-field" />
            <Text slot="label" className="paper-menu-label">
              {view.title}
            </Text>
          </MenuItem>
        </AriaMenu>
      </AriaPopover>
    </MenuTrigger>
  );
}

/** The edits summary and Review edits, which opens the history; off while the history is empty. */
function EditsSummaryPart({ summary }: { summary: EditsSummary }): ReactNode {
  const history = useCommand("edit.history");
  const reason = summary.reviewable ? reasonOf(history) : summary.text;
  const why = useDisabledReason(reason);
  return (
    <span className="paper-content-edits">
      <span className="paper-content-edits-text" role="status">
        {summary.text}
      </span>
      {history.availability.state === "hidden" ? null : (
        <>
          <AriaButton
            className="paper-tool-toggle"
            isDisabled={reason !== undefined}
            {...why.describedBy}
            onPress={() => history.run()}
          >
            <Icon name="clock" size={16} />
            <span>{laterMessage("content.edits.review")}</span>
          </AriaButton>
          {why.note}
        </>
      )}
      <span className="paper-organise-divider" aria-hidden="true" />
    </span>
  );
}

/** Why a command can't run, while it can't. */
function reasonOf(view: CommandView): string | undefined {
  return view.availability.state === "disabled" ? view.availability.reason : undefined;
}

/** Edit mode's toolbar for adding content. */
export function ContentToolbar({ tool, shape, hint, summary }: ContentToolbarProps): ReactNode {
  return (
    <Toolbar className="paper-content-toolbar" aria-label={laterMessage("content.toolbar")}>
      {summary === undefined ? null : <EditsSummaryPart summary={summary} />}
      <Tool tool="select" on={tool === "select"} />
      <Tool tool="edit-text" on={tool === "edit-text"} />
      <Tool tool="text" on={tool === "text"} />
      <Tool tool="image" on={tool === "image"} />
      <Shapes on={tool === "shape"} shape={shape} />
      <PageMarksMenu />
      <ToolsMenu />
      <span className="paper-content-end">
        <span className="paper-organise-divider" aria-hidden="true" />
        <CommandButton id="redact.open" icon="redact" label={laterMessage("content.redact")} />
        <CommandButton id="security.protect" icon="lock" label={laterMessage("content.protect")} />
      </span>
      {/* Under the row, over the page: the row keeps its width for the tools. */}
      <span className="paper-content-page-hint" role="status" title={hint}>
        {hint}
      </span>
    </Toolbar>
  );
}
