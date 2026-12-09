// What an edit in the reader's Edit mode sets off, seen from inside the page: the calls
// the page sends its workers, React's commits and the renders of the reader's root, the frames
// while a pointer moves, and when the last answer of an edit's work came back. The reader's e2e
// suite asserts the counts (apps/web/e2e/edit-mode-costs.e2e.test.ts) and the viewer's perf
// harness reports the times (packages/viewer/perf/edit-mode.ts). The probe goes in as an init
// script, before the reader's own code, so the reader carries no test code.

import type { Page } from "playwright";

/** The reader's bars whose draws are counted, by the class of the element each one draws. */
const BARS = { topBar: "paper-top-bar", leftRail: "paper-left-rail" } as const;

/** What one edit set off, counted from the last `mark()`. */
export interface EditCosts {
  /** The calls sent to a worker, by method. */
  readonly calls: Readonly<Record<string, number>>;
  /** React's commits. */
  readonly commits: number;
  /** The commits in which the reader's root component (`App`) rendered. */
  readonly appRenders: number;
  /** The commits in which the component drawing each of {@link BARS} rendered, by its key there. */
  readonly barRenders: Readonly<Record<keyof typeof BARS, number>>;
  /**
   * From the first `pointerup` to the last worker answer, in ms: the edit, its redraw and every
   * read that followed it. Null when no pointer was released, or nothing was answered after it.
   */
  readonly releaseToLastAnswerMs: number | null;
  /**
   * From the first `pointerup` to the last `render` answer: the page drawn as the edit left it,
   * without the reads Edit mode makes 800 ms later. Null as above.
   */
  readonly releaseToLastRenderMs: number | null;
}

/** The frames drawn between `startFrames()` and `stopFrames()`. */
export interface Frames {
  /** The time between consecutive frames, in ms. */
  readonly frameMs: readonly number[];
  /** Tasks over 50 ms, or null in a browser without the Long Tasks API (Firefox, WebKit). */
  readonly longTasks: number | null;
  /** The `pointermove` events the page received: browsers coalesce moves differently. */
  readonly pointerMoves: number;
  /**
   * The reads of layout (an element's box, size or scroll, a computed style) made while a
   * `pointermove` was dispatched. A read that follows a write to the page forces a layout at once.
   */
  readonly layoutReadsInMoves: number;
}

/** What the probe puts on `globalThis.__editModeProbe`. */
interface EditModeProbe {
  mark(): void;
  read(): EditCosts;
  settled(quietMs: number): Promise<void>;
  startFrames(): void;
  stopFrames(): Frames;
}

declare global {
  var __editModeProbe: EditModeProbe;
}

/**
 * The init script: pass it to `page.addInitScript` (or `context.addInitScript`). It must stay
 * self-contained, because Playwright sends its source to the page.
 *
 * It wraps `Worker`, so every call to a worker and every answer is seen (the SDK's protocol: a
 * call is `{ kind: "call", id, method }`, its answer `{ kind: "result", id }`), and stands in for
 * React DevTools' hook, which React calls on every commit, also in a production build. The
 * reader's root component is found by its props (`engine` and `updates`), whose names
 * minification keeps; a function component's fiber carries React's PerformedWork flag (1) after a
 * commit in which it rendered, as React DevTools reads it.
 *
 * It also removes the File System Access pickers, as the reader's e2e suite does: the reader then
 * opens files and pictures through an `<input type=file>`, whose chooser Playwright answers in
 * every browser.
 */
export function installEditModeProbe(): void {
  Reflect.deleteProperty(globalThis, "showOpenFilePicker");
  Reflect.deleteProperty(globalThis, "showSaveFilePicker");
  const calls: string[] = [];
  /** The calls not yet answered, by id: their methods. */
  const open = new Map<number, string>();
  let lastActivityAt = performance.now();
  let lastAnswerAt: number | null = null;
  let lastRenderAt: number | null = null;
  let releasedAt: number | null = null;
  let commits = 0;
  let appRenders = 0;
  let since = { calls: 0, commits: 0, appRenders: 0 };
  // The init script runs alone in the page: BARS is written out again, as the classes to watch.
  const barClasses: Record<string, string> = { topBar: "paper-top-bar", leftRail: "paper-left-rail" };
  const barRenders: Record<string, number> = { topBar: 0, leftRail: 0 };
  let barsSince: Record<string, number> = { ...barRenders };

  const NativeWorker = globalThis.Worker;
  class CountingWorker extends NativeWorker {
    constructor(url: string | URL, options?: WorkerOptions) {
      super(url, options);
      this.addEventListener("message", (event: MessageEvent<{ kind?: string; id?: number }>) => {
        if (event.data?.kind !== "result" || event.data.id === undefined) return;
        const method = open.get(event.data.id);
        open.delete(event.data.id);
        lastActivityAt = performance.now();
        lastAnswerAt = lastActivityAt;
        if (method === "render") lastRenderAt = lastActivityAt;
      });
    }
    // One signature for both of Worker's: (message, transfer) and (message, options).
    override postMessage(message: unknown, transferOrOptions?: Transferable[] | StructuredSerializeOptions): void {
      const call = message as { kind?: string; id?: number; method?: string } | null;
      if (call?.kind === "call" && call.id !== undefined && call.method !== undefined) {
        calls.push(call.method);
        open.set(call.id, call.method);
        lastActivityAt = performance.now();
      }
      // Identical calls: the branch only narrows the type, so TypeScript can pick Worker's overload.
      if (Array.isArray(transferOrOptions)) super.postMessage(message, transferOrOptions);
      else super.postMessage(message, transferOrOptions);
    }
  }
  globalThis.Worker = CountingWorker;

  type Fiber = {
    child: Fiber | null;
    sibling: Fiber | null;
    return: Fiber | null;
    alternate: Fiber | null;
    flags: number;
    type: unknown;
    stateNode: unknown;
    memoizedProps: unknown;
  };
  const PERFORMED_WORK = 1;
  const isApp = (fiber: Fiber) => {
    const props = fiber.memoizedProps;
    return props !== null && typeof props === "object" && "engine" in props && "updates" in props;
  };
  /** The component fiber that drew each bar's element at the last commit, by the element. */
  const lastOwnerByBar = new Map<unknown, Fiber>();
  /** The key in BARS of the bar `fiber` draws, if it is a bar's element. */
  const barOf = (fiber: Fiber): string | undefined => {
    const className = (fiber.memoizedProps as { className?: unknown } | null)?.className;
    if (typeof fiber.type !== "string" || typeof className !== "string") return undefined;
    const classes = className.split(" ");
    return Object.keys(barClasses).find((key) => classes.includes(barClasses[key] ?? ""));
  };
  /** The component that rendered the element `fiber`: its nearest ancestor that isn't an element. */
  const ownerOf = (fiber: Fiber): Fiber | null => {
    let owner = fiber.return;
    while (owner !== null && typeof owner.type === "string") owner = owner.return;
    return owner;
  };
  /** Counts a draw of `bar` when its component rendered in this commit. */
  const noteBar = (bar: string, element: Fiber) => {
    const owner = ownerOf(element);
    if (owner === null) return;
    const before = lastOwnerByBar.get(element.stateNode);
    lastOwnerByBar.set(element.stateNode, owner);
    const rendered = (owner.flags & PERFORMED_WORK) === PERFORMED_WORK;
    if (before !== undefined && before !== owner && rendered) barRenders[bar] = (barRenders[bar] ?? 0) + 1;
  };
  /**
   * Counts the bars whose component rendered in this commit. A component that rendered is the
   * other of its two fibers (React swaps them each render) and performed work; one in a subtree
   * React skipped is the same fiber as before, with the flags of the commit that last drew it.
   */
  const countBarRenders = (top: Fiber) => {
    const stack: Fiber[] = [top];
    while (stack.length > 0) {
      const fiber = stack.pop() as Fiber;
      if (fiber.sibling !== null) stack.push(fiber.sibling);
      if (fiber.child !== null) stack.push(fiber.child);
      const bar = barOf(fiber);
      if (bar !== undefined) noteBar(bar, fiber);
    }
  };
  Reflect.set(globalThis, "__REACT_DEVTOOLS_GLOBAL_HOOK__", {
    supportsFiber: true,
    isDisabled: false,
    renderers: new Map(),
    inject: () => 1,
    checkDCE: () => undefined,
    onCommitFiberRoot: (_id: number, root: { current: Fiber }) => {
      commits += 1;
      for (let fiber = root.current.child; fiber !== null; fiber = fiber.child) {
        if (!isApp(fiber)) continue;
        // A fiber without an alternate mounted in this commit; a re-render is what is counted.
        const rendered = (fiber.flags & PERFORMED_WORK) === PERFORMED_WORK;
        if (fiber.alternate !== null && rendered) appRenders += 1;
        break;
      }
      countBarRenders(root.current);
    },
    onCommitFiberUnmount: () => undefined,
    onPostCommitFiberRoot: () => undefined,
  });

  addEventListener(
    "pointerup",
    (event) => {
      releasedAt ??= event.timeStamp;
    },
    { capture: true },
  );

  let frameMs: number[] = [];
  let lastFrameAt: number | null = null;
  let recording = false;
  let longTasks = 0;
  let pointerMoves = 0;
  const longTasksKnown = PerformanceObserver.supportedEntryTypes.includes("longtask");
  if (longTasksKnown) {
    new PerformanceObserver((list) => {
      if (recording) longTasks += list.getEntries().length;
    }).observe({ type: "longtask" });
  }
  /**
   * Calls `count` on each read of layout: an element's box, size or scroll, or a computed style.
   * Nested in the installer, as the reader's page gets only the installer's own source.
   */
  function countLayoutReads(count: () => void): void {
    for (const name of ["getBoundingClientRect", "getClientRects"] as const) {
      const read: (this: Element) => unknown = Element.prototype[name];
      // Both take no arguments; the cast fits one wrapper to their two return types.
      Element.prototype[name] = function (this: Element) {
        count();
        return read.call(this);
      } as never;
    }
    const sizes = ["clientWidth", "clientHeight", "clientTop", "clientLeft"];
    const scrolls = ["scrollTop", "scrollLeft", "scrollWidth", "scrollHeight"];
    for (const name of [...sizes, ...scrolls]) countGetter(Element.prototype, name);
    // The offsets are HTMLElement's own. (The repo's lint keeps the bare DOM element types to UI
    // packages; this probe only runs in the reader's page.)
    for (const name of ["offsetWidth", "offsetHeight", "offsetTop", "offsetLeft"]) {
      countGetter(globalThis.HTMLElement.prototype, name);
    }
    const computedStyle = globalThis.getComputedStyle;
    globalThis.getComputedStyle = (element, pseudo) => {
      count();
      return computedStyle(element, pseudo);
    };

    function countGetter(prototype: object, name: string): void {
      const property = Object.getOwnPropertyDescriptor(prototype, name);
      const get = property?.get;
      // Every browser the suites run has each of these: a missing one would hide reads unseen.
      if (property === undefined || get === undefined) throw new Error(`no ${name} getter to count`);
      Object.defineProperty(prototype, name, {
        ...property,
        get(this: Element) {
          count();
          return get.call(this);
        },
      });
    }
  }

  let layoutReadsInMoves = 0;
  /** Whether a `pointermove` is being dispatched: from the window's capture to its bubbling. */
  let isDispatchingMove = false;
  const endMove = () => {
    isDispatchingMove = false;
  };
  addEventListener(
    "pointermove",
    () => {
      if (!recording) return;
      pointerMoves += 1;
      isDispatchingMove = true;
      // Added now, so it runs after every listener the page added to the window for the bubbling.
      addEventListener("pointermove", endMove, { once: true });
      // A handler that stops the move's propagation keeps it from the window's bubbling: the next
      // task ends the move then.
      setTimeout(endMove, 0);
    },
    { capture: true },
  );
  const countRead = () => {
    if (isDispatchingMove) layoutReadsInMoves += 1;
  };
  countLayoutReads(countRead);
  const onFrame = (at: number) => {
    if (!recording) return;
    if (lastFrameAt !== null) frameMs.push(at - lastFrameAt);
    lastFrameAt = at;
    requestAnimationFrame(onFrame);
  };

  globalThis.__editModeProbe = {
    mark: () => {
      since = { calls: calls.length, commits, appRenders };
      barsSince = { ...barRenders };
      releasedAt = null;
      lastAnswerAt = null;
      lastRenderAt = null;
    },
    read: () => {
      const byMethod: Record<string, number> = {};
      for (const method of calls.slice(since.calls)) byMethod[method] = (byMethod[method] ?? 0) + 1;
      const sinceRelease = (at: number | null) =>
        releasedAt !== null && at !== null && at > releasedAt ? at - releasedAt : null;
      return {
        calls: byMethod,
        commits: commits - since.commits,
        appRenders: appRenders - since.appRenders,
        barRenders: {
          topBar: (barRenders.topBar ?? 0) - (barsSince.topBar ?? 0),
          leftRail: (barRenders.leftRail ?? 0) - (barsSince.leftRail ?? 0),
        },
        releaseToLastAnswerMs: sinceRelease(lastAnswerAt),
        releaseToLastRenderMs: sinceRelease(lastRenderAt),
      };
    },
    settled: (quietMs) =>
      new Promise<void>((resolve) => {
        const check = () => {
          if (open.size === 0 && performance.now() - lastActivityAt >= quietMs) resolve();
          else setTimeout(check, 50);
        };
        check();
      }),
    startFrames: () => {
      frameMs = [];
      lastFrameAt = null;
      longTasks = 0;
      pointerMoves = 0;
      layoutReadsInMoves = 0;
      recording = true;
      requestAnimationFrame(onFrame);
    },
    stopFrames: () => {
      recording = false;
      isDispatchingMove = false;
      return { frameMs, longTasks: longTasksKnown ? longTasks : null, pointerMoves, layoutReadsInMoves };
    },
  };
}

/** Starts counting what the page sets off from now. */
export function markCosts(page: Page): Promise<void> {
  return page.evaluate(() => globalThis.__editModeProbe.mark());
}

/** What the page set off since the last {@link markCosts}. */
export function readCosts(page: Page): Promise<EditCosts> {
  return page.evaluate(() => globalThis.__editModeProbe.read());
}

/** Resolves once no worker call is open and none was sent or answered for `quietMs`. */
export function workersQuiet(page: Page, quietMs: number): Promise<void> {
  return page.evaluate((ms) => globalThis.__editModeProbe.settled(ms), quietMs);
}

/** Starts recording frames, long tasks and pointer moves. */
export function startFrames(page: Page): Promise<void> {
  return page.evaluate(() => globalThis.__editModeProbe.startFrames());
}

/** Stops recording and returns what {@link startFrames} recorded. */
export function stopFrames(page: Page): Promise<Frames> {
  return page.evaluate(() => globalThis.__editModeProbe.stopFrames());
}
