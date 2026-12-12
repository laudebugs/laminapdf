// Edit mode (Paper A01, A02), registered while a document is open: its toolbar for adding text,
// pictures and shapes, the inspector of what was added, the symbol picker and the notice for a file
// that isn't a picture, and the handlers of its commands. The controller does the work; this is
// what shows it.

import type { CommandHandlers } from "@laminapdf/comment/handlers";
import { KEYS } from "@laminapdf/comment/keys";
import {
  AnchoredMenu,
  type CommandRegistry,
  formatBytes,
  Inspector,
  type MenuEntry,
  type ModeRegistry,
  type Platform,
  type ShellLayout,
  type ToastQueue,
  useStoreState,
  useStoreStateEachFrame,
} from "@laminapdf/ui";
import {
  AltTextDialog,
  blockedReason,
  ContentInspector,
  type ContentShape,
  ContentToolbar,
  editsSummary,
  forbiddenReason,
  laterMessage,
  ParagraphInspector,
  registerContentCommands,
  SymbolPicker,
  type SymbolSection,
  type ToolRegistry,
  UnsupportedImageDialog,
} from "@laminapdf/ui/editing";
import type { Viewer } from "@laminapdf/viewer";
import { type ReactNode, useEffect, useRef, useState } from "react";
import { ContentController, hintFor } from "./controller.ts";
import { findSymbols, SYMBOL_GROUPS } from "./fonts/symbols.ts";
import type { ContentEngine, ContentFlow } from "./host.ts";
import { inspectorProps, paintOf, textLook } from "./inspector-props.ts";
import { nameOf } from "./objects.ts";
import type { Picked } from "./original.ts";
import { deleteLabelOf, originalInspectorProps } from "./original-inspector.ts";
import { PageMarksController } from "./page-marks/controller.ts";
import { PageMarksDialogs } from "./page-marks/dialogs.tsx";
import { textInspectorProps } from "./text-inspector.ts";

/** Edit mode's id among the modes. */
export const EDIT = "edit";

/** Each viewer's controller, once Edit mode has registered for it. */
const controllers = new WeakMap<Viewer, ContentController>();

/** Each viewer's page marks, with its content controller. */
const markControllers = new WeakMap<Viewer, PageMarksController>();

/**
 * The symbol font's id: the picker's cost line names its download. The line also says that nine
 * symbols use two tiny fonts instead, which the service worker installs.
 */
const SYMBOL_FONT = "noto-sans-symbols-2";

/** Props of `ContentMode`. */
export interface ContentModeProps {
  readonly engine: ContentEngine;
  readonly viewer: Viewer;
  readonly modes: ModeRegistry;
  readonly registry: CommandRegistry;
  readonly layout: ShellLayout;
  readonly flow: ContentFlow;
  readonly platform: Platform;
  readonly toasts: ToastQueue;
  /** The viewer's tool registry, which Edit mode's tools join (the app keeps one per viewer). */
  readonly tools: ToolRegistry;
}

/** Edit mode, registered while a document is open. */
export function ContentMode({
  engine,
  viewer,
  modes,
  registry,
  layout,
  flow,
  platform,
  toasts,
  tools,
}: ContentModeProps): ReactNode {
  const [controller, setController] = useState<ContentController | undefined>(undefined);
  const [marks, setMarks] = useState<PageMarksController | undefined>(undefined);
  useEffect(() => {
    const controller = new ContentController(engine, viewer, tools, layout, { platform, toasts, flow });
    controllers.set(viewer, controller);
    const pageMarks = new PageMarksController(engine, viewer, controller, { platform, toasts });
    markControllers.set(viewer, pageMarks);
    const unregister = modes.register({
      id: EDIT,
      title: laterMessage("command.mode.edit"),
      label: laterMessage("mode.edit"),
      icon: "edit-text",
      toolbar: () => <ContentBar controller={controller} edits={viewer.edits} />,
      enter: () => controller.enter(),
      leave: () => controller.leave(),
    });
    const commands = registerContentCommands(registry);
    // Fix it first and Add alternative text: to Edit mode, at the picture that needs words.
    const stopFix = flow.onFix(() => {
      if (modes.getState().current !== EDIT) modes.switchTo(EDIT);
      controller.fixAlt();
    });
    setController(controller);
    setMarks(pageMarks);
    return () => {
      setController(undefined);
      setMarks(undefined);
      commands();
      stopFix();
      controller.leave();
      unregister();
      controllers.delete(viewer);
      markControllers.delete(viewer);
      pageMarks.dispose();
    };
  }, [engine, viewer, modes, registry, layout, flow, platform, toasts, tools]);
  if (controller === undefined || marks === undefined) return null;
  return (
    <>
      <Dialogs controller={controller} />
      <ObjectMenu controller={controller} />
      <PageMarksDialogs controller={marks} />
    </>
  );
}

/** The toolbar, which starts with what the edit session has changed so far. */
function ContentBar({ controller, edits }: { controller: ContentController; edits: Viewer["edits"] }): ReactNode {
  // Read the slice, then build the summary: a selector making a new object on each read never settles.
  const summary = editsSummary(useStoreState(edits, (s) => s));
  const tool = useStoreState(controller, (s) => s.tool);
  const shape = useStoreState(controller, (s) => s.shape);
  const selected = useStoreState(controller, (s) => s.selected);
  const picked = useStoreState(controller, (s) => s.picked);
  const textPick = useStoreState(controller, (s) => s.textPick);
  return (
    <>
      <ContentToolbar tool={tool} shape={shape} hint={hintFor(tool, shape)} summary={summary} />
      {/* What the handles show, for a screen reader: which object `[` and `]` landed on. */}
      <span className="paper-visually-hidden" role="status">
        {selected === undefined
          ? picked === undefined
            ? textPick === undefined
              ? ""
              : controller.text.editor.announcement()
            : controller.originals.announcement()
          : laterMessage("content.object.selected", {
              kind: laterMessage(`content.${nameOf(selected)}` as "content.object.text"),
            })}
      </span>
    </>
  );
}

/** The symbol font while its file is still to be fetched (its size is what the picker names); `known` is only what makes this read again. */
function symbolFont(registry: ContentController["registry"], known: number) {
  return known < 0 ? undefined : registry.toFetch([SYMBOL_FONT])[0];
}

/** The symbol picker's groups, in the catalogue's words. */
function sections(): SymbolSection[] {
  return SYMBOL_GROUPS.map((group) => ({
    id: group.id,
    label: laterMessage(`content.symbols.${group.id}`),
    symbols: group.symbols,
  }));
}

/** The symbol picker and the refused file's notice. */
function Dialogs({ controller }: { controller: ContentController }): ReactNode {
  const open = useStoreState(controller, (s) => s.symbols);
  const unsupported = useStoreState(controller, (s) => s.unsupported);
  const asking = useStoreState(controller, (s) => s.askingAlt);
  // Read again once a font has been fetched (`known` changes), when its cost is gone.
  const known = useStoreState(controller, (s) => s.known);
  const font = symbolFont(controller.registry, known);
  return (
    <>
      <SymbolPicker
        open={open}
        sections={sections()}
        find={findSymbols}
        onPick={(character) => controller.insertSymbol(character)}
        onClose={() => controller.pickSymbol(false)}
        cost={
          font?.bytes === undefined
            ? undefined
            : laterMessage("content.symbols.cost", { font: font.family, size: formatBytes(font.bytes) })
        }
      />
      <AltTextDialog file={asking} onAnswer={(alt) => controller.answerAlt(alt)} />
      <UnsupportedImageDialog file={unsupported} onClose={() => controller.dismissUnsupported()} />
    </>
  );
}

/** The inspector for what Edit mode has selected or is typing, while the shell's layout holds it. */
export function ContentInspectorView({ viewer, layout }: { viewer: Viewer; layout: ShellLayout }): ReactNode {
  const controller = controllers.get(viewer);
  if (controller === undefined) return null;
  return <ObjectInspector controller={controller} viewer={viewer} layout={layout} />;
}

/** The inspector's frame, named for what it holds: an object that was added, or content the page already had. */
function ObjectInspector({
  controller,
  viewer,
  layout,
}: {
  controller: ContentController;
  viewer: Viewer;
  layout: ShellLayout;
}): ReactNode {
  const original = useStoreState(controller, (s) => s.picked !== undefined);
  const text = useStoreState(controller, (s) => s.textPick !== undefined);
  return (
    <Inspector
      layout={layout}
      label={laterMessage(
        text ? "content.text.inspector" : original ? "content.inspector.original" : "content.inspector",
      )}
      onDeselect={() => controller.clearSelection()}
    >
      <InspectorBody controller={controller} viewer={viewer} />
    </Inspector>
  );
}

/** What the inspector holds: the box being typed into, or the selected object. */
function InspectorBody({ controller, viewer }: { controller: ContentController; viewer: Viewer }): ReactNode {
  // Each field on its own: the whole state changes with every hover and drag move.
  const typing = useStoreState(controller, (s) => s.typing);
  const selected = useStoreState(controller, (s) => s.selected);
  const picking = useStoreState(controller, (s) => s.picked !== undefined);
  const textPick = useStoreState(controller, (s) => s.textPick);
  const textTyping = useStoreState(controller, (s) => s.textTyping);
  const keepRatio = useStoreState(controller, (s) => s.keepRatio);
  const known = useStoreState(controller, (s) => s.known);
  const blocked = useStoreState(viewer.edits, (s) => s.blocked);
  const forbidden = useStoreState(viewer.edits, (s) => s.forbidden);
  const locked = blockedReason(blocked) ?? forbiddenReason(forbidden, "edit");
  if (textPick !== undefined && typing === undefined && selected === undefined) {
    return <ParagraphInspector {...textInspectorProps(controller, textPick, { typing: textTyping, locked, known })} />;
  }
  if (typing !== undefined) {
    const found = typing.id === undefined ? undefined : controller.itemsOn(typing.page).find((i) => i.id === typing.id);
    return (
      <ContentInspector
        title={laterMessage("content.object.text")}
        context={
          typing.id === undefined
            ? laterMessage("content.context.new", { page: typing.page + 1 })
            : laterMessage("content.context", { page: (found?.page ?? typing.page) + 1 })
        }
        text={textLook(controller, {
          fontId: typing.look.fontId,
          size: typing.look.size,
          bold: typing.look.bold,
          italic: typing.look.italic,
          align: typing.look.align,
          colour: paintOf(typing.look.color),
          text: typing.text,
          apply: (change) => controller.setLook(change),
          addFont: () => void controller.addFont(),
          known,
        })}
        onDone={() => controller.done()}
        {...(locked === undefined ? {} : { locked })}
      />
    );
  }
  if (selected === undefined) return picking ? <PickedInspector controller={controller} viewer={viewer} /> : null;
  return (
    <ContentInspector
      {...inspectorProps(controller, selected, {
        keepRatio,
        known,
        locked,
        addFont: () => void controller.addFont(),
      })}
    />
  );
}

/**
 * Whether a picture dropped or pasted now goes on the page `viewer` shows: Edit mode is on, and the
 * document may change. The desktop names a picture it refuses as a file that doesn't open.
 */
export function placesPictures(viewer: Viewer, modes: ModeRegistry): boolean {
  return modes.getState().current === EDIT && controllers.get(viewer)?.editable() === true;
}

/**
 * Places the first picture of `files` in the document `viewer` shows, at `client` in the viewport
 * when given, as a drop or a paste in Edit mode does; nothing while `placesPictures` is false.
 */
export function placePictures(
  viewer: Viewer,
  modes: ModeRegistry,
  files: readonly File[],
  client?: { readonly clientX: number; readonly clientY: number },
): void {
  if (placesPictures(viewer, modes)) void controllers.get(viewer)?.placeAt(files, client);
}

/**
 * The handlers of Edit mode's commands for the document `viewer` shows. Each switches to Edit
 * mode first, so the palette's Add text works in any mode, and finds the mode's controller when it
 * runs: the controller is made once the document is open.
 */
export function contentActions(viewer: Viewer, modes: ModeRegistry): CommandHandlers {
  const on = (run: (controller: ContentController) => void) => () => {
    if (modes.getState().current !== EDIT) modes.switchTo(EDIT);
    const controller = controllers.get(viewer);
    if (controller !== undefined) run(controller);
  };
  const marks = (run: (marks: PageMarksController) => void) => () => {
    if (modes.getState().current !== EDIT) modes.switchTo(EDIT);
    const controller = markControllers.get(viewer);
    if (controller !== undefined) run(controller);
  };
  return {
    "tool.select": on((c) => c.useTool("select")),
    "tool.edit-text": on((c) => c.useTool("edit-text")),
    "edit.edit-text": on((c) => c.editText()),
    "edit.finish-text": on((c) => c.finishText()),
    "edit.revert-text": on((c) => c.revertText()),
    "tool.add-text": on((c) => c.useTool("text")),
    "tool.image": on((c) => c.useTool("image")),
    "tool.shape": (args?: unknown) =>
      on((c) => c.useTool("shape", args === undefined ? undefined : (args as ContentShape)))(),
    "edit.add-watermark": marks((m) => m.openAdd("watermark")),
    "edit.add-header-footer": marks((m) => m.openAdd("headerFooter")),
    "edit.add-bates": marks((m) => m.openAdd("bates")),
    "edit.manage-page-marks": marks((m) => void m.openManage()),
    "edit.insert-symbol": on((c) => c.pickSymbol(true)),
    "edit.replace-image": on((c) => {
      const item = c.getState().selected;
      const [image] = c.getState().picked?.objects ?? [];
      if (item?.kind === "image") void c.pickImage(item);
      else if (image?.kind === "image") void c.pickImage("picked");
    }),
    "edit.alt-text": on((c) => c.fixAlt()),
    "edit.crop-image": on((c) => c.focusCrop()),
    "edit.duplicate": on((c) => c.duplicateSelection()),
    "edit.delete-object": on((c) => c.deleteSelection()),
    "edit.bring-to-front": on((c) => c.arrangeSelection("front")),
    "edit.bring-forward": on((c) => c.arrangeSelection("forward")),
    "edit.send-backward": on((c) => c.arrangeSelection("backward")),
    "edit.send-to-back": on((c) => c.arrangeSelection("back")),
  };
}

/** The inspector for the objects the file already had. */
function PickedInspector({ controller, viewer }: { controller: ContentController; viewer: Viewer }): ReactNode {
  const picked = useStoreState(controller, (s) => s.picked);
  const fieldFocus = useStoreState(controller, (s) => s.fieldFocus);
  const keepRatio = useStoreState(controller, (s) => s.keepRatio);
  // A point dragged changes it with each move of the pointer: its fields follow once a frame.
  const revision = useStoreStateEachFrame(controller, (s) => s.revision);
  // Both reads come first: a hook on the right of `??` would run only while the session isn't blocked.
  const blocked = useStoreState(viewer.edits, (s) => s.blocked);
  const forbidden = useStoreState(viewer.edits, (s) => s.forbidden);
  const locked = blockedReason(blocked) ?? forbiddenReason(forbidden, "edit");
  const claims = useStoreState(controller.flow, (s) => s.claims);
  const frame = useRef<HTMLDivElement>(null);
  // Fix it first asked for the focus in Alternative text: it goes there once the field is drawn,
  // which is when a pick is shown, so a new pick tries again.
  useEffect(() => {
    if (picked === undefined) return;
    const selector = fieldFocus === "alt" ? "textarea" : "[data-content-crop] input";
    const field = fieldFocus === undefined ? undefined : frame.current?.querySelector<HTMLElement>(selector);
    if (field === undefined || field === null) return;
    field.focus();
    controller.fieldFocused();
  }, [fieldFocus, picked, controller]);
  if (picked === undefined) return null;
  const [one] = picked.objects;
  return (
    <div ref={frame}>
      <ContentInspector
        {...originalInspectorProps(controller, picked, {
          keepRatio,
          revision,
          locked,
          needsAlt: claims.names.pdfua !== undefined,
          altText: one?.alt ?? "",
        })}
      />
    </div>
  );
}

/** What the context menu does. */
type MenuChoice =
  | "front"
  | "forward"
  | "backward"
  | "back"
  | "replace"
  | "duplicate"
  | "delete"
  | "editPoints"
  | "releaseClip"
  | "releaseMask";

/** What a context menu item adds to its id and label: its icon, which every item has, and the rest. */
type EntryExtra = Partial<MenuEntry<MenuChoice>> & Pick<MenuEntry<MenuChoice>, "icon">;

/** Edit points, Release clipping and Release mask for what the file had, each off with its reason when it doesn't apply. */
function existingEntries(
  controller: ContentController,
  picked: Picked | undefined,
  entry: (id: MenuChoice, label: string, extra: EntryExtra) => MenuEntry<MenuChoice>,
): MenuEntry<MenuChoice>[] {
  if (picked === undefined) return [];
  const path = picked.objects.length === 1 && picked.objects[0]?.kind === "path";
  const covered = controller.originals.coverOf(picked);
  const unless = (applies: boolean, why: Parameters<typeof laterMessage>[0]): Partial<MenuEntry<MenuChoice>> =>
    applies ? {} : { isDisabled: true, disabledReason: laterMessage(why) };
  return [
    entry("editPoints", laterMessage("content.original.menu.editPoints"), {
      icon: "polygon",
      shortcut: { mac: "Return", other: "Enter" },
      ...unless(path, "content.original.menu.notPath"),
    }),
    entry("releaseClip", laterMessage("content.original.menu.releaseClip"), {
      icon: "crop",
      ...unless(covered.clipped, "content.original.menu.notClipped"),
    }),
    entry("releaseMask", laterMessage("content.original.menu.releaseMask"), {
      icon: "eye",
      ...unless(covered.masked, "content.original.menu.notMasked"),
    }),
  ];
}

/** The context menu (A05): arrange, Replace image…, Edit points and the releases for what the file had, Duplicate for what was added, and Delete last. */
function ObjectMenu({ controller }: { controller: ContentController }): ReactNode {
  const at = useStoreState(controller, (s) => s.menuAt);
  const selected = useStoreState(controller, (s) => s.selected);
  const picked = useStoreState(controller, (s) => s.picked);
  const refused = picked?.objects.some((o) => o.readOnly !== undefined) === true;
  const image = selected?.kind === "image" || (picked?.objects.length === 1 && picked.objects[0]?.kind === "image");
  const entry = (id: MenuChoice, label: string, extra: EntryExtra): MenuEntry<MenuChoice> => ({
    id,
    label,
    ...(refused ? { isDisabled: true, disabledReason: laterMessage("content.original.menu.unsupported") } : {}),
    ...extra,
  });
  const items: MenuEntry<MenuChoice>[] = [
    ...(selected === undefined ? [] : [entry("duplicate", laterMessage("content.duplicate"), { icon: "copy" })]),
    entry("front", laterMessage("content.bringToFront"), { icon: "layers" }),
    entry("forward", laterMessage("content.bringForward"), { icon: "layers" }),
    entry("backward", laterMessage("content.sendBackward"), { icon: "layers" }),
    entry("back", laterMessage("content.sendToBack"), { icon: "layers" }),
    entry("replace", laterMessage("content.original.menu.replaceFile"), {
      icon: "replace",
      ...(image ? {} : { isDisabled: true, disabledReason: laterMessage("content.original.menu.notImage") }),
    }),
    ...existingEntries(controller, picked, entry),
    entry(
      "delete",
      selected !== undefined
        ? laterMessage(`content.delete.${selected.kind}`)
        : picked === undefined
          ? ""
          : deleteLabelOf(picked),
      {
        icon: "delete",
        isDestructive: true,
        shortcut: { mac: "Backspace", other: "Delete" },
      },
    ),
  ];
  return (
    <AnchoredMenu
      at={at ?? null}
      open={at !== undefined}
      onClose={() => controller.closeMenu()}
      aria-label={laterMessage("content.original.menu")}
      items={items}
      platform={KEYS}
      onAction={(choice) => runChoice(controller, choice)}
    />
  );
}

/** Runs a context menu choice. */
function runChoice(controller: ContentController, choice: MenuChoice): void {
  const item = controller.getState().selected;
  if (choice === "duplicate") controller.duplicateSelection();
  else if (choice === "delete") controller.deleteSelection();
  else if (choice === "replace") void controller.pickImage(item?.kind === "image" ? item : "picked");
  else if (choice === "editPoints") void controller.originals.editPoints();
  else if (choice === "releaseClip") void controller.originals.releaseClip();
  else if (choice === "releaseMask") void controller.originals.releaseMask();
  else controller.arrangeSelection(choice);
}
