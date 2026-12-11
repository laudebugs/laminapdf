// Switching views (docs/guidelines/motion.md §3): opening a document from the home screen, closing it
// again, switching modes and the Reader toggle each run inside a same-document view transition. The
// root carries `data-view-switch="<kind>"` while one runs; the styles (view-switch.css) leave the
// root out of the capture, so the page canvas and the chrome stay live and take input, and name
// only the parts the kind moves. Where view transitions are missing, the page is hidden, or motion
// is reduced (the system's setting or Settings › Reduce motion), the switch is a plain update.

import { useLayoutEffect, useRef, useState } from "react";
import { flushSync } from "react-dom";

/**
 * What a switch moves: `open` moves the home screen away over the document and `close` brings it
 * back (the two directions of one move), `mode` cross-fades the mode's toolbar row, and `reader`
 * swaps the page view for the reading column.
 */
export type ViewSwitchKind = "open" | "close" | "mode" | "reader";

/** The newest transition: it owns the root's attribute, which an older one leaves alone when it ends. */
let newest: symbol | undefined;

/**
 * How long a transition may wait to capture the old view before the switch goes without it: two
 * view durations. A window that draws no frames, such as one behind another on macOS, never
 * captures, and its view would never change.
 */
const CAPTURE_DEADLINE_MS = 500;

/** Whether motion is reduced, by the system's setting or by Settings › Reduce motion (`data-motion`). */
function reducesMotion(doc: Document): boolean {
  if (doc.documentElement.getAttribute("data-motion") === "reduce") return true;
  return doc.defaultView?.matchMedia?.("(prefers-reduced-motion: reduce)").matches === true;
}

/**
 * Runs `update`, a React state change that swaps one view for another, inside a view transition of
 * `kind`: the browser keeps the old look of the parts `kind` names, React renders the new view at
 * once (`flushSync`, so it is in the DOM when the browser captures it), and the parts cross-fade
 * within `duration-view`. Without `document.startViewTransition`, with the page hidden, or with
 * motion reduced, `update` runs straight away.
 */
export function switchView(update: () => void, kind: ViewSwitchKind): void {
  const doc = typeof document === "undefined" ? undefined : document;
  if (doc?.startViewTransition === undefined || doc.visibilityState === "hidden" || reducesMotion(doc)) {
    update();
    return;
  }
  const root = doc.documentElement;
  const token = Symbol();
  newest = token;
  root.setAttribute("data-view-switch", kind);
  const ended = () => {
    if (newest !== token) return;
    newest = undefined;
    root.removeAttribute("data-view-switch");
  };
  let updated = false;
  const run = () => {
    if (updated) return;
    updated = true;
    flushSync(update);
  };
  const transition = doc.startViewTransition(run);
  const deadline = setTimeout(() => {
    if (updated) return;
    transition.skipTransition();
    run();
    ended();
  }, CAPTURE_DEADLINE_MS);
  const captured = () => clearTimeout(deadline);
  transition.updateCallbackDone.then(captured, captured);
  // A skipped transition (a newer one started, or the page was hidden) still runs `update`.
  transition.ready.catch(() => undefined);
  void transition.finished.catch(() => undefined).then(ended);
}

/**
 * The view the screen shows, named by `view`: when `kindOf(shown, view)` names a switch, the
 * screen keeps the old view for the frame the browser captures, then takes the newest one inside
 * `switchView`. Otherwise it shows `view` at once. For a switch that a store makes, such as the
 * engine opening a document, rather than a handler that could call `switchView` itself.
 */
export function useViewSwitch<View extends string>(
  view: View,
  kindOf: (from: View, to: View) => ViewSwitchKind | undefined,
): View {
  const [shown, setShown] = useState(view);
  const kind = kindOf(shown, view);
  // No switch: follow `view` now (React's "adjust state when a prop changes" pattern).
  if (kind === undefined && shown !== view) setShown(view);
  // The switch runs a frame later, and shows the newest view by then, which this ref holds.
  const latest = useRef(view);
  useLayoutEffect(() => {
    latest.current = view;
  });
  useLayoutEffect(() => {
    if (kind !== undefined) switchView(() => setShown(latest.current), kind);
  }, [kind]);
  // A switch is pending: keep the old view for the frame the browser captures.
  return kind === undefined ? view : shown;
}
