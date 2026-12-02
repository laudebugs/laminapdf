// The toast region (§7.20): one polite live region, present before any toast arrives so screen
// readers announce each one, showing at most three, newest at the bottom. Each toast leaves after
// 4 s; hovering or focusing the region pauses every timer. There is no error toast: an error
// belongs where it happened, in a notice or a field.

import { MOTION } from "@laminapdf/tokens";
import {
  type ReactNode,
  type RefObject,
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
  useSyncExternalStore,
} from "react";
import { Toast, type ToastAction } from "../components/notice.js";
import { Leaving } from "./presence.js";

/** At most this many toasts show; a new one pushes the oldest out. */
const MAX_VISIBLE = 3;

/** The longest delay `setTimeout` keeps; a longer one would fire at once. */
const LONGEST_TIMER = 2 ** 31 - 1;

/** What a toast says. */
export interface ToastOptions {
  /** What happened: "Copied", "Highlights exported". */
  message: string;
  /** One action, such as "Undo"; also offer it elsewhere (a menu, a shortcut), since a toast goes away. */
  action?: ToastAction;
  /**
   * A second button that only dismisses the toast ("Later"), for a toast that waits on the user and
   * so never times out; its action stays offered elsewhere.
   */
  dismissLabel?: string;
  /** How long it stays, in ms; 4 s when left out. `Infinity` keeps it until it is dismissed. */
  timeout?: number;
}

/** A shown toast. */
export interface ToastHandle {
  /** Removes it now. */
  dismiss(): void;
}

interface Entry {
  readonly key: number;
  readonly options: ToastOptions;
}

/** The toasts waiting to be shown by one `ToastRegion`. */
export class ToastQueue {
  #entries: readonly Entry[] = [];
  #next = 0;
  readonly #listeners = new Set<() => void>();

  /** Shows a toast and returns the handle that dismisses it. */
  add(options: ToastOptions): ToastHandle {
    const key = this.#next++;
    this.#entries = [...this.#entries, { key, options }].slice(-MAX_VISIBLE);
    this.#emit();
    return { dismiss: () => this.#remove(key) };
  }

  /** For `ToastRegion`: calls `listener` when the toasts change; returns the unsubscribe. */
  readonly subscribe = (listener: () => void): (() => void) => {
    this.#listeners.add(listener);
    return () => this.#listeners.delete(listener);
  };

  /** For `ToastRegion`: the toasts now, oldest first. */
  readonly entries = (): readonly Entry[] => this.#entries;

  /** For `ToastRegion`: removes a toast by key. */
  remove(key: number): void {
    this.#remove(key);
  }

  #remove(key: number): void {
    const next = this.#entries.filter((e) => e.key !== key);
    if (next.length === this.#entries.length) return;
    this.#entries = next;
    this.#emit();
  }

  #emit(): void {
    for (const listener of this.#listeners) listener();
  }
}

/** Props of `ToastRegion`. */
export interface ToastRegionProps {
  /** The queue whose toasts it shows. */
  queue: ToastQueue;
  /** The region's name, for landmark navigation: "Notifications". */
  "aria-label": string;
}

/** The custom property dialogs and sheets keep their foot above, while toasts show. */
const CLEARANCE = "--ui-toast-clearance";

/**
 * Keeps `--ui-toast-clearance` on the root at the height the toasts take from the window's
 * foot (0 without a toast), so an open dialog's or sheet's actions stay above them: toasts sit in
 * a layer above modals, and must not cover the button that confirms one.
 */
function useToastClearance(list: RefObject<HTMLElement | null>): void {
  useLayoutEffect(() => {
    const element = list.current;
    if (element === null) return;
    const root = document.documentElement;
    const measure = () => {
      const shown = element.childElementCount > 0;
      const clearance = shown ? Math.max(0, window.innerHeight - element.getBoundingClientRect().top) : 0;
      if (clearance === 0) root.style.removeProperty(CLEARANCE);
      else root.style.setProperty(CLEARANCE, `${Math.ceil(clearance)}px`);
    };
    measure();
    const observer = new ResizeObserver(measure);
    observer.observe(element);
    window.addEventListener("resize", measure);
    return () => {
      observer.disconnect();
      window.removeEventListener("resize", measure);
      root.style.removeProperty(CLEARANCE);
    };
  }, [list]);
}

/** The region toasts appear in. Render it once, near the root, before any toast is added. */
export function ToastRegion({ queue, "aria-label": label }: ToastRegionProps): ReactNode {
  const entries = useSyncExternalStore(queue.subscribe, queue.entries, queue.entries);
  const list = useRef<HTMLDivElement>(null);
  useToastClearance(list);
  const [hovered, setHovered] = useState(false);
  const [focused, setFocused] = useState(false);
  const paused = hovered || focused;
  const region = useRef<HTMLElement>(null);
  const returnTo = useRef<HTMLElement | null>(null);
  // A toast that leaves takes its focused action with it, and the browser sends no blur: notice
  // that focus fell out of the region, resume the timers and put focus back where it came from.
  // biome-ignore lint/correctness/useExhaustiveDependencies: entries changing is what to check after.
  useLayoutEffect(() => {
    if (!focused || region.current?.contains(document.activeElement) === true) return;
    setFocused(false);
    if (returnTo.current?.isConnected === true) returnTo.current.focus();
    returnTo.current = null;
  }, [entries, focused]);
  // A toast about to leave turns inert, which would drop a focused action's focus to the page:
  // focus goes back where it came from first, before the inert toast paints, as it does once a
  // toast is gone (above).
  const [leavings, setLeavings] = useState(0);
  // biome-ignore lint/correctness/useExhaustiveDependencies: a toast starting to leave is what to check after.
  useLayoutEffect(() => {
    // Only when focus is in the toast that is leaving (marked data-exiting by now), not in another.
    if (leavings === 0 || document.activeElement?.closest(".paper-toast[data-exiting]") == null) return;
    if (returnTo.current?.isConnected === true) returnTo.current.focus();
    returnTo.current = null;
    setFocused(false);
  }, [leavings]);
  return (
    <section
      ref={region}
      aria-label={label}
      className="paper-toast-region"
      // React Aria leaves elements marked as its top layer outside a modal's inert, so a toast
      // shown over a dialog is still announced and its action still reachable.
      data-react-aria-top-layer=""
      onPointerEnter={() => setHovered(true)}
      onPointerLeave={() => setHovered(false)}
      onFocus={(e) => {
        const from = e.relatedTarget;
        if (!focused && from instanceof HTMLElement && !e.currentTarget.contains(from)) returnTo.current = from;
        setFocused(true);
      }}
      onBlur={(e) => {
        if (e.currentTarget.contains(e.relatedTarget)) return;
        setFocused(false);
        returnTo.current = null;
      }}
    >
      <div role="status" className="paper-toast-list" ref={list}>
        {entries.map((entry) => (
          <TimedToast
            key={entry.key}
            entry={entry}
            paused={paused}
            onLeaving={() => setLeavings((n) => n + 1)}
            onDone={() => queue.remove(entry.key)}
          />
        ))}
      </div>
    </section>
  );
}

interface TimedToastProps {
  entry: Entry;
  paused: boolean;
  /** Called as the toast starts to leave, before it turns inert. */
  onLeaving: () => void;
  /** Called once it has left: the queue drops it. */
  onDone: () => void;
}

/** One toast with its own timer, which stops while `paused` and resumes with the time it had left. */
function TimedToast({ entry, paused, onLeaving, onDone }: TimedToastProps): ReactNode {
  // The compiler can't follow the latest-value ref kept here for effects (useEffectEvent could replace it).
  "use no memo";
  const remaining = useRef(entry.options.timeout ?? MOTION.toast);
  // Done is the toast leaving: it fades out for the panel's exit time, then leaves the queue.
  const [leaving, setLeaving] = useState(false);
  const leave = useRef(onDone);
  leave.current = onDone;
  const starting = useRef(onLeaving);
  starting.current = onLeaving;
  const done = useRef(() => {
    starting.current();
    setLeaving(true);
  });
  useEffect(() => {
    if (!leaving) return;
    const timer = setTimeout(() => leave.current(), MOTION["exit-panel"]);
    return () => clearTimeout(timer);
  }, [leaving]);
  useEffect(() => {
    if (paused || leaving || !(remaining.current <= LONGEST_TIMER)) return;
    const started = performance.now();
    const timer = setTimeout(() => done.current(), remaining.current);
    return () => {
      clearTimeout(timer);
      remaining.current -= performance.now() - started;
    };
  }, [paused, leaving]);
  const { message, action, dismissLabel } = entry.options;
  return (
    <Leaving leaving={leaving}>
      <Toast
        {...(dismissLabel === undefined ? {} : { dismiss: { label: dismissLabel, onPress: () => done.current() } })}
        {...(action === undefined
          ? {}
          : {
              action: {
                label: action.label,
                onPress: () => {
                  action.onPress();
                  done.current();
                },
              },
            })}
      >
        {message}
      </Toast>
    </Leaving>
  );
}
