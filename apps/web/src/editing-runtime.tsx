// The parts of the edit session that wait until a document is open (loaded with import(), as the
// print and properties dialogs are, #380): the edit commands registered, the toasts (edit-toasts.ts);
// the confirmation before the reader closes or replaces a document with unsaved changes (O03, with
// Save, or Save a copy… when saving would invalidate a signature); saving's questions and its strip
// (save-flow.ts, O02); and the interaction mode that reads pointer input on the page (select, unless
// a later tool is chosen).

import type { ArticleThread } from "@laminapdf/sdk";
import {
  Button,
  type CommandRegistry,
  countMessage,
  Dialog,
  type EditControls,
  type KeyPlatform,
  type ModeRegistry,
  message,
  Notice,
  type Platform,
  pageLabel,
  RAIL_DRAWER_QUERY,
  type RailTab,
  type ReaderController,
  type ShellLayout,
  stepThreadPart,
  type ToastQueue,
  useMediaQuery,
  usePhone,
  useStoreState,
} from "@laminapdf/ui";
import { InitialViewEditing, showInitialView } from "@laminapdf/ui/dialogs";
import {
  attachTools,
  ClaimBadges,
  ClaimsCheckDialog,
  ClaimsStrip,
  conflictLine,
  HistoryPanel,
  RemoveSignaturesDialog,
  registerEditCommands,
  type SaveSignature,
  SaveStrip,
} from "@laminapdf/ui/editing";
import { TEXT_CURSOR_PROPERTY, type Viewer } from "@laminapdf/viewer";
import { type ReactNode, useEffect, useRef, useState } from "react";
import { CommentMode } from "./comment/mode.tsx";
import { ContentMode } from "./content/mode.tsx";
import { showEditToasts } from "./edit-toasts.ts";
import { toolsOf } from "./edit-tools.tsx";
import { type EditActions, HISTORY_TAB } from "./editing.tsx";
import { FormDesignMode } from "./forms/design/mode.tsx";
import { FormMode } from "./forms/mode.tsx";
import { confirmEntries } from "./forms/pending.ts";
import { LinkEditing } from "./links.tsx";
import { type OrganiseController, OrganiseMode } from "./organise.tsx";
import type { PageInfo } from "./outline.ts";
import { RedactMode } from "./redact/mode.tsx";
import type { SaveFlow } from "./save-flow.ts";
import { SanitiseEditing } from "./security/sanitise.tsx";
import type { Engine } from "./session.ts";
import { followedPart, goToThreadPart } from "./thread-parts.ts";

/** Toasts after undos and redos, and when a restarted worker lost the edits. */
function useEditToasts(viewer: Viewer, engine: Engine, toasts: ToastQueue): void {
  useEffect(() => showEditToasts(viewer.edits, toasts), [viewer, toasts]);
  const lost = useStoreState(engine, (s) => s.editsLost);
  const seen = useRef(lost);
  useEffect(() => {
    if (lost === seen.current) return;
    seen.current = lost;
    toasts.add({ message: message("edit.toast.lost") });
  }, [lost, toasts]);
}

/**
 * The reader's close guard while there are unsaved changes: the confirmation's state, resolved by
 * its buttons. Clean documents close without asking.
 */
function useCloseGuard(reader: ReaderController, viewer: Viewer) {
  const edits = viewer.edits;
  const [asking, setAsking] = useState<((leave: boolean) => void) | undefined>(undefined);
  // The question waiting for an answer: a second close while the dialog shows (the address
  // changing twice) answers the first "stay", so no caller is left waiting for good.
  const pending = useRef<((leave: boolean) => void) | undefined>(undefined);
  useEffect(() => {
    return reader.setCloseGuard(async () => {
      // Answers the form refused were never kept: closing asks, then drops them (E8 plan §10).
      if (!(await confirmEntries(viewer, "close"))) return false;
      if (edits.getState().history.unsaved === 0) return true;
      pending.current?.(false);
      return new Promise<boolean>((resolve) => {
        pending.current = resolve;
        setAsking(() => resolve);
      });
    });
  }, [reader, edits, viewer]);
  const answer = (leave: boolean) => {
    asking?.(leave);
    pending.current = undefined;
    setAsking(undefined);
  };
  return { asking: asking !== undefined, answer };
}

/**
 * The confirmation (O03): Save, then close; Don't save, which loses the changes; or Cancel. A save
 * that fails or is cancelled keeps the document open, the failure shown under the top bar. When
 * saving would invalidate a signature (`conflict`), Save is Save a copy…: the copy is written
 * without it, the file stays signed, and the document closes once the copy is written.
 */
function CloseDialog({
  isOpen,
  fileName,
  unsaved,
  conflict,
  copyTitle,
  onAnswer,
  onSave,
  onCopy,
}: {
  isOpen: boolean;
  fileName: string;
  unsaved: number;
  /** The signatures a save would invalidate, when it would; undefined otherwise. */
  conflict: readonly SaveSignature[] | undefined;
  /** Save a copy…'s name here: "Save a copy…", or "Download a copy" where the browser downloads it. */
  copyTitle: string;
  onAnswer: (leave: boolean) => void;
  onSave: () => Promise<boolean>;
  onCopy: () => Promise<boolean>;
}): ReactNode {
  const count = countMessage(unsaved, { one: "edit.close.one", many: "edit.close.many" });
  return (
    <Dialog
      isOpen={isOpen}
      isRequired
      role="alertdialog"
      onOpenChange={(open) => {
        if (!open) onAnswer(false);
      }}
      onEscape={() => onAnswer(false)}
      title={message("edit.close.title", { file: fileName })}
      description={conflict === undefined ? count : `${count} ${conflictLine(conflict)}`}
      actions={
        <>
          <Button variant="danger" onPress={() => onAnswer(true)}>
            {message("edit.close.discard")}
          </Button>
          <Button onPress={() => onAnswer(false)}>{message("edit.close.cancel")}</Button>
          {conflict === undefined ? (
            <Button variant="primary" autoFocus onPress={() => void onSave().then(onAnswer)}>
              {message("edit.close.save")}
            </Button>
          ) : (
            <Button variant="primary" autoFocus onPress={() => void onCopy().then(onAnswer)}>
              {copyTitle}
            </Button>
          )}
        </>
      }
    />
  );
}

/**
 * Shows the panel the open document asks for when it opens (O13, E3 plan §5): Outline for
 * /UseOutlines, Pages for /UseThumbs, focus mode for /FullScreen; /UseAttachments and /UseOC open
 * nothing until the reader has those panels. The engine reads it once the first page painted.
 * Where the rail covers the page (a drawer, the phone's sheet) it stays shut: opening it there
 * would hide the page the person just opened.
 */
function useOpeningPanel(engine: Engine, layout: ShellLayout): void {
  // The compiler can't follow the latest-value ref kept here for effects (useEffectEvent could replace it).
  "use no memo";
  const opening = useStoreState(engine, (s) => s.opening);
  const covers = useMediaQuery(RAIL_DRAWER_QUERY);
  // Read when the document opens, not followed: resizing the window later opens nothing.
  const covering = useRef(covers);
  covering.current = covers;
  useEffect(() => {
    const show = (tab: string) => {
      if (covering.current) return;
      layout.setRailTab(tab);
      layout.setRailOpen(true);
    };
    switch (opening?.pageMode) {
      case "outlines":
        show("outline");
        break;
      case "thumbnails":
        show("pages");
        break;
      case "fullScreen":
        if (!layout.getState().focus) layout.toggleFocus();
        break;
      default:
        break;
    }
  }, [opening, layout]);
}

/** Passes pointer input on the view to the interaction mode on. */
function useTools(viewer: Viewer, reader: ReaderController): void {
  const tools = toolsOf(viewer.edits);
  useEffect(() => {
    const element = viewer.element;
    return attachTools(tools, {
      element,
      textCursorProperty: TEXT_CURSOR_PROPERTY,
      scrollBy: (dx, dy) => element.scrollBy(dx, dy),
    });
  }, [viewer, tools]);
  // One mode: the reader machine's. A `set-mode` turns the tool on; a name no tool has goes back
  // to the tool on, so the machine never names a mode nothing reads.
  useEffect(() => {
    const follow = () => {
      const state = reader.getState();
      if (state.phase !== "open" || state.mode === tools.getState().current) return;
      if (!tools.use(state.mode)) reader.setMode(tools.getState().current);
    };
    follow();
    const stops = [reader.subscribe(follow), tools.subscribe(() => reader.setMode(tools.getState().current))];
    return () => {
      for (const stop of stops) stop();
    };
  }, [reader, tools]);
}

/** Props of `EditingRuntime`. */
export interface EditingRuntimeProps {
  readonly engine: Engine;
  readonly viewer: Viewer;
  readonly registry: CommandRegistry;
  readonly toasts: ToastQueue;
  /** Where files come from and go: Comment mode's attached files and custom stamps. */
  readonly platform: Platform;
  readonly fileName: string;
  readonly flow: SaveFlow;
  /** The shell's layout: the panel the document asks for opens in it. */
  readonly layout: ShellLayout;
  /** The Organise mode's state for this document, the shell's modes and how shortcut chips are written. */
  readonly organise: OrganiseController;
  readonly modes: ModeRegistry;
  readonly keys: KeyPlatform;
}

/** Asks the browser to confirm closing the tab while `unsaved`; its own prompt, whose words can't be set. */
function useBeforeUnload(unsaved: boolean): void {
  useEffect(() => {
    if (!unsaved) return;
    const ask = (event: BeforeUnloadEvent) => {
      event.preventDefault();
      // Older browsers ask only when `returnValue` is set.
      event.returnValue = "";
    };
    window.addEventListener("beforeunload", ask);
    return () => window.removeEventListener("beforeunload", ask);
  }, [unsaved]);
}

/** The modes that edit what the pages hold, each registered while a document is open: Comment, Fill & Sign, Edit, Form design and Redact. */
function ContentModes(props: {
  readonly engine: Engine;
  readonly viewer: Viewer;
  readonly modes: ModeRegistry;
  readonly registry: CommandRegistry;
  readonly layout: ShellLayout;
  readonly flow: SaveFlow;
  readonly platform: Platform;
  readonly toasts: ToastQueue;
  readonly fileName: string;
}): ReactNode {
  const { engine, viewer, modes, registry, layout, flow, platform, toasts, fileName } = props;
  return (
    <>
      <CommentMode {...{ engine, viewer, modes, registry, layout, flow, platform, toasts, fileName }} />
      <FormMode {...{ engine, viewer, modes, registry, flow, platform, toasts, fileName }} />
      <ContentMode {...{ engine, viewer, modes, registry, layout, flow, platform, toasts }} />
      <FormDesignMode {...{ engine, viewer, modes, registry, layout, flow }} />
      <RedactMode {...{ engine, viewer, modes, registry, layout, flow }} />
    </>
  );
}

/** The edit session's runtime for the document `viewer` shows; draws the close confirmation and saving's questions. */
export function EditingRuntime({
  engine,
  viewer,
  registry,
  toasts,
  platform,
  fileName,
  flow,
  layout,
  ...organising
}: EditingRuntimeProps): ReactNode {
  useEffect(() => registerEditCommands(registry), [registry]);
  useEffect(() => flow.start(), [flow]);
  useEditToasts(viewer, engine, toasts);
  useTools(viewer, engine.reader);
  useOpeningPanel(engine, layout);
  const guard = useCloseGuard(engine.reader, viewer);
  const unsaved = useStoreState(viewer.edits, (s) => s.history.unsaved);
  const asking = useStoreState(flow, (s) => s.asking);
  const plan = useStoreState(flow, (s) => s.plan);
  const claims = useStoreState(flow, (s) => s.claims);
  const phone = usePhone();
  useBeforeUnload(unsaved > 0);
  return (
    <>
      <LinkEditing engine={engine} viewer={viewer} registry={registry} toasts={toasts} />
      <CloseDialog
        isOpen={guard.asking}
        fileName={fileName}
        unsaved={unsaved}
        conflict={plan?.constraint === "conflict" ? plan.wouldInvalidate : undefined}
        copyTitle={flow.copyTitle()}
        onAnswer={guard.answer}
        onSave={() => flow.save("save")}
        onCopy={() => flow.copy()}
      />
      <RemoveSignaturesDialog
        signatures={asking?.kind === "signatures" ? asking.signatures : undefined}
        copy={asking?.kind === "signatures" ? asking.copy : undefined}
        onAnswer={(yes) => flow.answer(yes)}
      />
      <ClaimsCheckDialog
        claims={claims}
        open={asking?.kind === "conformance"}
        saving={asking?.kind === "conformance" && asking.saving}
        onAnswer={(answer) => flow.answer(answer)}
      />
      <InitialViewEditing engine={engine} viewer={viewer} fitWindowHasNoEffect />
      <SanitiseEditing
        engine={engine}
        viewer={viewer}
        layout={layout}
        toasts={toasts}
        platform={platform}
        fileName={fileName}
        keys={organising.keys}
        phone={phone}
      />
      <ContentModes
        engine={engine}
        viewer={viewer}
        modes={organising.modes}
        registry={registry}
        layout={layout}
        flow={flow}
        platform={platform}
        toasts={toasts}
        fileName={fileName}
      />
      <OrganiseMode
        controller={organising.organise}
        fileName={fileName}
        engine={engine}
        viewer={viewer}
        modes={organising.modes}
        registry={registry}
        keys={organising.keys}
      />
    </>
  );
}

/**
 * Under the top bar: how the file saves when that isn't plain (signed, rewritten, or a save that
 * breaks a signature), and the last save that failed, with Try again (O02).
 */
export function SaveNotices({ flow }: { flow: SaveFlow }): ReactNode {
  const plan = useStoreState(flow, (s) => s.plan);
  const failure = useStoreState(flow, (s) => s.failure);
  const claims = useStoreState(flow, (s) => s.claims);
  return (
    <>
      {failure === undefined ? null : (
        <div className="web-save-failure">
          <Notice tone="danger" title={message("save.failed", { name: failure.name, reason: failure.reason })} />
          {failure.retry ? (
            <Button size={26} onPress={() => flow.retry()}>
              {message("save.failed.retry")}
            </Button>
          ) : null}
          <Button variant="ghost" size={26} onPress={() => flow.dismissFailure()}>
            {message("save.failed.dismiss")}
          </Button>
        </div>
      )}
      <SaveStrip plan={plan} copy={{ label: flow.copyTitle(), onPress: () => void flow.copy() }} />
      <ClaimsStrip
        claims={claims}
        onDetails={() => flow.showCheck()}
        onAddAlt={claims.issues.some((i) => i.needsAlt) ? () => flow.fix() : undefined}
      />
    </>
  );
}

/** The claim badge in the status bar while an edit breaks a claim the file makes (A07). */
export function ClaimStatus({ flow }: { flow: SaveFlow }): ReactNode {
  const claims = useStoreState(flow, (s) => s.claims);
  return <ClaimBadges claims={claims} onPress={() => flow.showCheck()} />;
}

/** The History tab (O01), once the document has an edit session: the rail lists it last. */
export function historyTab(edits: EditControls, pages: readonly PageInfo[], openedAt: number | undefined): RailTab {
  return {
    id: HISTORY_TAB,
    label: message("edit.history"),
    panel: (
      <HistoryPanel
        edits={edits}
        headingLevel={3}
        pageName={(index) => pageLabel(pages, index)}
        {...(openedAt === undefined ? {} : { openedAt })}
      />
    ),
  };
}

/**
 * The delegated edit commands' handlers for the document `viewer` shows: Show history, Initial
 * view…, the page turns, the saves, Download a copy with the edits while there are any
 * (`unsaved`), and Next and Previous thread part while the file has threads.
 */
export function editActions(
  engine: Engine,
  layout: ShellLayout,
  viewer: Viewer,
  flow: SaveFlow,
  state: { readonly unsaved: boolean; readonly threads: readonly ArticleThread[]; readonly claimsAtRisk: boolean },
): EditActions {
  const { unsaved, threads, claimsAtRisk } = state;
  // Next and Previous thread part only while the file has threads: without, they stay out of view.
  const step = (direction: 1 | -1) => () => {
    const part = stepThreadPart(threads, followedPart(threads), direction);
    if (part !== undefined) goToThreadPart(viewer, threads, part);
  };
  // A failed turn is said by the session's failure toast (edit-toasts.ts).
  const rotate = (delta: 90 | -90) => () =>
    void engine.rotatePage(viewer.getState().currentPage, delta).catch(() => undefined);
  return {
    "edit.history": () => {
      layout.setRailTab(HISTORY_TAB);
      layout.setRailOpen(true);
    },
    "organise.initial-view": () => showInitialView(true),
    ...(claimsAtRisk ? { "edit.check-claims": () => flow.showCheck() } : {}),
    "pages.rotate-right": rotate(90),
    "pages.rotate-left": rotate(-90),
    "file.save": () => void flow.save("save"),
    "file.save-as": () => void flow.save("save-as"),
    "file.save-optimised": () => void flow.save("optimised"),
    ...(unsaved ? { "file.save-copy": () => void flow.copy() } : {}),
    ...(threads.length === 0 ? {} : { "nav.next-thread-part": step(1), "nav.previous-thread-part": step(-1) }),
  };
}
