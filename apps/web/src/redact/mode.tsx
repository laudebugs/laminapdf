// Redact mode (Paper G08), registered while a document is open: a tool of Edit, so the mode switcher
// shows Edit selected. Its toolbar in Edit's place with the banner a signature calls for and the
// preview's notice, the Review tab, the mark's inspector, the status bar's note that saving keeps
// the marks only, and the handlers of its commands. The controller does the work; this is what
// shows it. Loaded with later.ts once a document is open, so none of it is in the startup script.

import {
  Button,
  type CommandRegistry,
  Inspector,
  type ModeRegistry,
  Notice,
  type RailTab,
  type ShellLayout,
  StatusBarItem,
  useStoreState,
} from "@laminapdf/ui";
import {
  laterMessage,
  RedactInspector,
  RedactReviewPanel,
  RedactToolbar,
  registerRedactCommands,
  restrictionsOf,
  SignatureDetails,
} from "@laminapdf/ui/editing";
import type { Viewer } from "@laminapdf/viewer";
import { type ReactNode, useEffect, useState, useSyncExternalStore } from "react";
import { toolsOf } from "../edit-tools.tsx";
import type { SaveFlow } from "../save-flow.ts";
import type { Engine } from "../session.ts";
import { lockedReason, RedactController, type RedactState } from "./controller.ts";
import { REDACT, REVIEW_TAB } from "./ids.ts";
import { type Box, fillName, rowsOf } from "./marks.ts";

/** Edit mode's id: Redact's parent among the modes. */
const EDIT = "edit";

/** Each viewer's controller, once Redact mode has registered for it. */
const controllers = new WeakMap<Viewer, RedactController>();

/** The event the selection's toolbar sends the viewer for Mark for redaction (selection.tsx). */
const MARK_FOR_REDACTION = "lamina-mark-redaction";

/** Props of `RedactMode`. */
export interface RedactModeProps {
  readonly engine: Engine;
  readonly viewer: Viewer;
  readonly modes: ModeRegistry;
  readonly registry: CommandRegistry;
  readonly layout: ShellLayout;
  readonly flow: SaveFlow;
}

/** Redact mode, registered while a document is open. */
export function RedactMode({ engine, viewer, modes, registry, layout, flow }: RedactModeProps): ReactNode {
  // The banner's copy goes through saving as it is now; a new flow keeps the mode and its state.
  const [saving] = useState(() => ({ flow }));
  useEffect(() => {
    saving.flow = flow;
  }, [saving, flow]);
  useEffect(() => {
    const made = new RedactController(engine, viewer, toolsOf(viewer.edits), layout);
    controllers.set(viewer, made);
    const unregister = modes.register({
      id: REDACT,
      parent: EDIT,
      title: laterMessage("command.mode.redact"),
      label: laterMessage("mode.redact"),
      icon: "redact",
      toolbar: () => <RedactBar controller={made} saving={saving} />,
      enter: () => made.enter(),
      leave: () => made.leave(),
    });
    const commands = registerRedactCommands(registry);
    const stopListening = listenForMarkSelection(viewer, modes);
    return () => {
      stopListening();
      commands();
      unregister();
      made.dispose();
      controllers.delete(viewer);
    };
  }, [engine, viewer, modes, registry, layout, saving]);
  return null;
}

/** Switches to Redact mode, then runs `run` with its controller once it can mark. */
function inRedact(viewer: Viewer, modes: ModeRegistry, run: (controller: RedactController) => void): void {
  const controller = controllers.get(viewer);
  if (controller === undefined) return;
  if (modes.getState().current !== REDACT) modes.switchTo(REDACT);
  controller.whenReady(() => run(controller));
}

/**
 * Marks `box` of page `page` for redaction in Redact mode: what Comment mode's covered-text notice
 * offers for the shape that hides text.
 */
export function markCovered(viewer: Viewer, modes: ModeRegistry, page: number, box: Box): void {
  inRedact(viewer, modes, (c) => void c.markArea(page, box));
}

/**
 * The handlers of Redact mode's commands for the document `viewer` shows. Each switches to Redact
 * first, so the palette's Mark text works in any mode. A phone gets only Redact on a larger screen,
 * which says why the mode isn't there.
 */
export function redactActions(viewer: Viewer, modes: ModeRegistry, phone: boolean) {
  if (phone) return { "redact.on-larger-screen": () => undefined } as const;
  const on = (run: (controller: RedactController) => void) => () => inRedact(viewer, modes, run);
  return {
    "redact.open": on(() => undefined),
    "redact.mark-selection": () => markSelected(viewer, modes),
    "redact.mark-text": on((c) => c.use("text")),
    "redact.mark-area": on((c) => c.use("area")),
    "redact.preview": on((c) => c.togglePreview()),
    "redact.accept-all": on((c) => void c.acceptAll()),
    "redact.next-to-review": on((c) => c.next()),
    "redact.done": () => modes.switchTo(EDIT),
  } as const;
}

/** Marks the selected text in Redact mode: its lines are read before the mode's toolbar moves the page. */
function markSelected(viewer: Viewer, modes: ModeRegistry): void {
  const taken = controllers.get(viewer)?.takeSelection();
  if (taken !== undefined) inRedact(viewer, modes, (c) => void c.markSelection(taken));
}

/** Listens for the selection toolbar's Mark for redaction on the viewer's element. */
function listenForMarkSelection(viewer: Viewer, modes: ModeRegistry): () => void {
  const mark = () => markSelected(viewer, modes);
  viewer.element.addEventListener(MARK_FOR_REDACTION, mark);
  return () => viewer.element.removeEventListener(MARK_FOR_REDACTION, mark);
}

/** The controller's whole state, followed. */
function useRedactState(controller: RedactController): RedactState {
  return useSyncExternalStore(
    (listener) => controller.subscribe(listener),
    () => controller.getState(),
  );
}

/** The toolbar, the banner a signature calls for and, while previewing, the notice above the page. */
function RedactBar({ controller, saving }: { controller: RedactController; saving: { flow: SaveFlow } }): ReactNode {
  const state = useRedactState(controller);
  const copy = saving.flow.copyTitle().replace(/…$/, "");
  const hint = laterMessage(state.preview ? "redact.hint.preview" : `redact.hint.${state.tool}`);
  return (
    <div className="web-form-bar">
      <RedactToolbar tool={state.tool} preview={state.preview} count={state.marks.length} hint={hint} />
      {state.banner === undefined ? null : (
        <section className="web-comment-banner" aria-label={laterMessage("comment.banner")}>
          <Notice tone="danger" title={laterMessage("comment.certified.title")}>
            {laterMessage(BANNER_WORDS[state.banner.kind], { copy })}
          </Notice>
          <Button size={30} onPress={() => void saving.flow.copy()}>
            {saving.flow.copyTitle()}
          </Button>
          <SignatureDetails restrictions={restrictionsOf(state.banner.violations)} />
        </section>
      )}
      {state.preview ? (
        <div className="web-comment-covered">
          <Notice tone="neutral" title={laterMessage("redact.preview.title")}>
            {laterMessage("redact.preview.body")}
          </Notice>
        </div>
      ) : null}
    </div>
  );
}

/** The banner's words for each signature that forbids marks. */
const BANNER_WORDS = {
  p1: "redact.certified.p1",
  p2: "redact.certified.p2",
  usageRights: "redact.usageRights",
} as const;

/** The Review tab (G08) while Redact is the mode; undefined otherwise. */
export function redactReviewTab(viewer: Viewer, pageName: (index: number) => string): RailTab | undefined {
  const controller = controllers.get(viewer);
  if (controller === undefined) return undefined;
  return {
    id: REVIEW_TAB,
    label: laterMessage("redact.review"),
    panel: <Review controller={controller} viewer={viewer} pageName={pageName} />,
  };
}

/** The Review tab's panel, following the marks. */
function Review(props: {
  controller: RedactController;
  viewer: Viewer;
  pageName: (index: number) => string;
}): ReactNode {
  const { controller } = props;
  const state = useRedactState(controller);
  const blocked = useStoreState(props.viewer.edits, (s) => s.blocked);
  const forbidden = useStoreState(props.viewer.edits, (s) => s.forbidden);
  const locked = lockedReason(state.preview, { blocked, forbidden });
  return (
    <RedactReviewPanel
      rows={rowsOf(state)}
      selected={state.selected}
      pageName={props.pageName}
      {...(locked === undefined ? {} : { locked })}
      onSelect={(row) => controller.select(row.id, true)}
      onReview={(row, review) => void controller.review(row.id, review)}
      onAcceptAll={() => void controller.acceptAll()}
      onNext={() => controller.next()}
    />
  );
}

/** The inspector of the selected mark, while the shell's layout holds it. */
export function RedactInspectorView({ viewer, layout }: { viewer: Viewer; layout: ShellLayout }): ReactNode {
  const controller = controllers.get(viewer);
  if (controller === undefined) return null;
  return (
    <Inspector layout={layout} label={laterMessage("redact.inspector")} onDeselect={() => controller.select(undefined)}>
      <InspectorBody controller={controller} viewer={viewer} />
    </Inspector>
  );
}

/** The selected mark's fields. */
function InspectorBody({ controller, viewer }: { controller: RedactController; viewer: Viewer }): ReactNode {
  const state = useRedactState(controller);
  const blocked = useStoreState(viewer.edits, (s) => s.blocked);
  const forbidden = useStoreState(viewer.edits, (s) => s.forbidden);
  const mark = state.marks.find((m) => m.id === state.selected);
  const row = rowsOf(state).find((r) => r.id === state.selected);
  if (mark === undefined || row === undefined) return null;
  const locked = lockedReason(state.preview, { blocked, forbidden });
  const fill = fillName(mark);
  return (
    <RedactInspector
      row={row}
      context={laterMessage("redact.page", { page: mark.page + 1 })}
      overlayText={mark.mark.look?.overlayText ?? ""}
      fill={fill}
      {...(locked === undefined ? {} : { locked })}
      onOverlayText={(text) => void controller.setOverlay(mark.id, text)}
      onFill={(next) => void controller.setFill(mark.id, next)}
      onReview={(review) => void controller.review(mark.id, review)}
      onDelete={() => void controller.remove(mark.id)}
    />
  );
}

/** The status bar's note while Redact is the mode: saving keeps the marks only (G08). */
export function RedactStatus({ modes, layout }: { modes: ModeRegistry; layout: ShellLayout }): ReactNode {
  const current = useSyncExternalStore(
    (listener) => modes.subscribe(listener),
    () => modes.getState().current === REDACT,
  );
  if (!current) return null;
  return (
    <StatusBarItem
      onPress={() => {
        layout.setRailTab(REVIEW_TAB);
        layout.setRailOpen(true);
      }}
    >
      {laterMessage("redact.status")}
    </StatusBarItem>
  );
}
