// Switching views (docs/guidelines/motion.md §3): opening a document from the home screen, closing it
// again, switching modes and the Reader toggle each run inside a same-document view transition. The
// root carries `data-view-switch="<kind>"` while one runs; the styles (view-switch.css) leave the
// root out of the capture, so the page canvas and the chrome stay live and take input, and name
// only the parts the kind moves. Where view transitions are missing, the page is hidden, or motion
// is reduced (the system's setting or Settings › Reduce motion), the switch is a plain update.

import { useLayoutEffect, useReducer, useRef } from "react";
import { flushSync } from "react-dom";

/**
 * What a switch moves: `open` brings a document in over the home screen and `close` takes it away
 * (the two directions of one move), `mode` cross-fades the mode's toolbar row and the inspector,
 * and `reader` swaps the page view for the reading column.
 */
export type ViewSwitchKind = "open" | "close" | "mode" | "reader";

/** The newest transition: it owns the root's attribute, which an older one leaves alone when it ends. */
let newest: symbol | undefined;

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
  const transition = doc.startViewTransition(() => flushSync(update));
  // A skipped transition (a newer one started, or the page was hidden) still runs `update`.
  transition.ready.catch(() => undefined);
  void transition.finished
    .catch(() => undefined)
    .then(() => {
      if (newest !== token) return;
      newest = undefined;
      root.removeAttribute("data-view-switch");
    });
}

/**
 * `value` as the screen shows it: when `kindOf(shown, value)` names a switch, the screen keeps the
 * old value for the frame the browser captures, then takes the newest one inside `switchView`.
 * Otherwise (the same view, only its details changed) it shows `value` at once. For a switch that
 * a store makes, such as the engine opening a document, rather than a handler that could call
 * `switchView` itself. `value` may be a new object every render: `kindOf` compares what matters.
 */
export function useViewSwitch<T>(value: T, kindOf: (from: T, to: T) => ViewSwitchKind | undefined): T {
  // What the screen shows, kept in a ref: a value the switch hasn't reached yet must not render.
  const shown = useRef(value);
  const latest = useRef(value);
  const [, redraw] = useReducer((count: number) => count + 1, 0);
  const kind = kindOf(shown.current, value);
  useLayoutEffect(() => {
    latest.current = value;
    if (kind === undefined) shown.current = value;
  });
  useLayoutEffect(() => {
    if (kind === undefined) return;
    // The switch runs a frame later, and shows the newest value by then.
    switchView(() => {
      shown.current = latest.current;
      redraw();
    }, kind);
  }, [kind]);
  return kind === undefined ? value : shown.current;
}
