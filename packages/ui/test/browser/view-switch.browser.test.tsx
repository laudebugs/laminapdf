// View switches (docs/guidelines/motion.md §3): switchView runs a view change inside a same-document
// view transition of its kind, within duration-view, with the root left out of the capture so the
// rest of the page stays live and takes clicks; useViewSwitch does the same for a change a store
// makes. Under reduced motion (the system's or Settings' data-motion) and where view transitions
// are missing, the switch is a plain update. Focus lands where it would without a transition.

import { MOTION } from "@laminapdf/tokens";
import { useEffect, useRef, useState } from "react";
import { afterEach, describe, expect, it, onTestFinished } from "vitest";
import { commands, server } from "vitest/browser";
import {
  ModeRegistry,
  ReaderShell,
  ShellLayout,
  switchView,
  useViewSwitch,
  type ViewSwitchKind,
} from "../../src/index.ts";
import { cleanup, renderIn } from "./render.tsx";

/** What a test presses: the switch between the canvas's two views. */
interface Control {
  toggle: (kind: ViewSwitchKind) => void;
}

/** A mode's toolbar row above the canvas: the row's content changes with the mode; the canvas doesn't. */
function Modes({ control }: { control: Control }) {
  const [edit, setEdit] = useState(false);
  control.toggle = (kind) => switchView(() => setEdit((on) => !on), kind);
  return (
    <>
      <div className="paper-reader-secondary">{edit ? "Edit tools" : "Read"}</div>
      <main className="paper-reader-canvas">Pages</main>
    </>
  );
}

/** A screen that a store switches: the home screen, whose heading takes focus as it shows, or the document. */
function Screens({ store }: { store: { set?: (view: "home" | "document") => void } }) {
  const [view, setView] = useState<"home" | "document">("document");
  store.set = setView;
  const shown = useViewSwitch(view, (a, b) => (a === b ? undefined : b === "document" ? "open" : "close"));
  return <main className="paper-reader-canvas">{shown === "home" ? <Home /> : <p>Document</p>}</main>;
}

function Home() {
  const heading = useRef<HTMLHeadingElement>(null);
  useEffect(() => heading.current?.focus(), []);
  return (
    <div className="paper-open-scroll">
      <h1 ref={heading} tabIndex={-1}>
        Open a PDF
      </h1>
    </div>
  );
}

/**
 * The reader's canvas, showing the home screen or the pages, with a button outside it. `hasRow`:
 * the document has a row on the home screen's Recent list, and the pages' box is marked as its.
 */
function Canvas({ control, onOutside, hasRow }: { control: Control; onOutside?: () => void; hasRow: boolean }) {
  const [pages, setPages] = useState(false);
  control.toggle = (kind) => switchView(() => setPages((shown) => !shown), kind);
  return (
    <>
      <button type="button" onClick={onOutside}>
        Outside
      </button>
      <main className="paper-reader-canvas" style={{ position: "relative", blockSize: "200px" }}>
        {pages ? (
          <div data-document-view={hasRow || undefined} style={{ position: "absolute", inset: 0 }}>
            <p>Pages</p>
          </div>
        ) : (
          <div className="paper-open-scroll">
            <h1>Home</h1>
            <button type="button" className="paper-recent-row" data-document-origin={hasRow || undefined}>
              report.pdf
            </button>
          </div>
        )}
      </main>
    </>
  );
}

/** The canvas, rendered, and its switch. */
function canvas({ onOutside, hasRow = false }: { onOutside?: () => void; hasRow?: boolean } = {}): {
  host: HTMLElement;
  toggle: (kind: ViewSwitchKind) => void;
} {
  const control: Control = { toggle: () => {} };
  const host = renderIn(
    <Canvas control={control} hasRow={hasRow} {...(onOutside === undefined ? {} : { onOutside })} />,
  );
  return { host, toggle: (kind) => control.toggle(kind) };
}

/**
 * The running animations of the view transition's pseudo-elements, by pseudo-element. Only those
 * whose keyframes have resolved: WebKit lists an animation for a frame before it has any.
 */
function pseudoAnimations(): Map<string, Animation> {
  return new Map(
    document.getAnimations().flatMap((a) => {
      const effect = a.effect as KeyframeEffect | null;
      const pseudo = effect?.pseudoElement;
      return pseudo?.startsWith("::view-transition") && effect?.getKeyframes().length ? [[pseudo, a] as const] : [];
    }),
  );
}

const newView = () => pseudoAnimations().get("::view-transition-new(paper-view)");
const oldHome = () => pseudoAnimations().get("::view-transition-old(paper-home)");
const newHome = () => pseudoAnimations().get("::view-transition-new(paper-home)");
const documentGroup = () => pseudoAnimations().get("::view-transition-group(paper-document)");

/** The box an animation of a group's size ends at: its last keyframe's width and height, in px. */
function endSize(animation: Animation): [number, number] {
  const last = (animation.effect as KeyframeEffect).getKeyframes().at(-1);
  return [Number.parseFloat(String(last?.width)), Number.parseFloat(String(last?.height))];
}

/** The two lengths of a keyframe's translate in px ("16px 0px", or calc() in Firefox); [0, 0] without one. */
function translateOf(keyframe: Keyframe | undefined): [number, number] {
  const lengths = [...String(keyframe?.translate ?? "").matchAll(/(-?[\d.]+)px/g)].map((m) => Number(m[1]));
  return [lengths[0] ?? 0, lengths[1] ?? 0];
}

/** Where an animation moves from: its first keyframe's translate. */
const from = (animation: Animation) => translateOf((animation.effect as KeyframeEffect).getKeyframes()[0]);

/** Where an animation moves to: its last keyframe's translate. */
const to = (animation: Animation) => translateOf((animation.effect as KeyframeEffect).getKeyframes().at(-1));

const switching = () => document.documentElement.getAttribute("data-view-switch");

/** Pins the system's motion preference for one test. */
async function prefer(value: "reduce" | "no-preference"): Promise<void> {
  await commands.reducedMotion(value);
  onTestFinished(() => commands.reducedMotion(null));
}

// A transition still running would carry into the next test.
afterEach(async () => {
  await expect.poll(switching).toBe(null);
  cleanup();
});

describe("switchView", () => {
  it("fades only the home screen, out as a document opens and back in as it closes, with no slide", async () => {
    await prefer("no-preference");
    const { host, toggle } = canvas();
    toggle("open");
    expect(switching()).toBe("open");
    await expect.poll(oldHome).toBeDefined();
    const leaving = oldHome() as Animation;
    expect(leaving.effect?.getTiming().duration).toBe(MOTION["exit-panel"]);
    expect(to(leaving)).toEqual([0, 0]);
    // The page canvas is never captured, so the document draws live from the first frame.
    expect(newView()).toBeUndefined();
    expect(host.textContent).toContain("Pages");
    await leaving.finished;
    await expect.poll(switching).toBe(null);
    toggle("close");
    // WebKit lists the close's animation as the old home's (#1108); only a leftover of the open,
    // which WebKit kept until #1101 stopped the exits filling forwards, ever matched here.
    if (server.browser !== "webkit") {
      await expect.poll(newHome).toBeDefined();
      const coming = newHome() as Animation;
      expect(coming.effect?.getTiming().duration).toBe(MOTION.view);
      expect(from(coming)).toEqual([0, 0]);
    }
    await expect.poll(() => host.textContent).toContain("Home");
  });

  for (const kind of ["open", "reader", "mode"] as const) {
    it(`leaves none of its animations behind once a ${kind} switch ends`, async () => {
      // An animation that fills forwards outlives the transition's parts in WebKit, and listing the
      // document's animations then crashes the page.
      await prefer("no-preference");
      const { toggle } = canvas();
      toggle(kind);
      await expect.poll(switching).toBe(null);
      const kept = document
        .getAnimations()
        .filter((a) => a.effect?.getTiming().fill === "forwards" || a.effect?.getTiming().fill === "both");
      expect(kept.map((a) => (a as CSSAnimation).animationName)).toEqual([]);
    });
  }

  it("grows a listed document out of its Recent row, and shrinks it back into the row", async () => {
    await prefer("no-preference");
    const { host, toggle } = canvas({ hasRow: true });
    const row = host.querySelector(".paper-recent-row") as HTMLElement;
    const rowSize = [row.offsetWidth, row.offsetHeight];
    toggle("open");
    await expect.poll(documentGroup).toBeDefined();
    const opening = documentGroup() as Animation;
    expect(opening.effect?.getTiming().duration).toBe(MOTION.view);
    const box = host.querySelector("[data-document-view]") as HTMLElement;
    expect(endSize(opening)).toEqual([box.offsetWidth, box.offsetHeight]);
    await opening.finished;
    await expect.poll(switching).toBe(null);
    toggle("close");
    await expect.poll(documentGroup).toBeDefined();
    expect(endSize(documentGroup() as Animation)).toEqual(rowSize);
  });

  it("moves no document box when the document has no row on the home screen", async () => {
    await prefer("no-preference");
    const { toggle } = canvas();
    toggle("open");
    // After a close, WebKit lists the open's animation as the new home's (#1108).
    await expect.poll(() => oldHome() ?? newHome()).toBeDefined();
    expect(documentGroup()).toBeUndefined();
  });

  it("raises the Reader toggle's column a little as it fades in", async () => {
    await prefer("no-preference");
    const { toggle } = canvas();
    toggle("reader");
    await expect.poll(newView).toBeDefined();
    expect(from(newView() as Animation)).toEqual([0, 8]);
  });

  it("captures only the home screen, so nothing else is frozen, and lets clicks through to the live page", async () => {
    await prefer("no-preference");
    let clicks = 0;
    const { toggle } = canvas({
      onOutside: () => {
        clicks += 1;
      },
    });
    toggle("open");
    await expect.poll(oldHome).toBeDefined();
    expect([...pseudoAnimations().keys()].some((p) => p.includes("(root)"))).toBe(false);
    // The pseudo-elements cover the window while the transition runs; the click reaches the page.
    const outside = document.querySelector("button") as HTMLButtonElement;
    const box = outside.getBoundingClientRect();
    const hit = document.elementFromPoint(box.x + box.width / 2, box.y + box.height / 2);
    expect(hit).toBe(outside);
    outside.click();
    expect(clicks).toBe(1);
  });

  it("cross-fades a mode's toolbar row in place, leaving the canvas still", async () => {
    await prefer("no-preference");
    const control: Control = { toggle: () => {} };
    renderIn(<Modes control={control} />);
    control.toggle("mode");
    await expect.poll(() => pseudoAnimations().get("::view-transition-new(paper-mode-row)")).toBeDefined();
    const row = pseudoAnimations().get("::view-transition-new(paper-mode-row)") as Animation;
    expect(row.effect?.getTiming().duration).toBe(MOTION["enter-small"]);
    expect(from(row)).toEqual([0, 0]);
    expect(pseudoAnimations().has("::view-transition-new(paper-view)")).toBe(false);
  });

  it("switches at once under the system's reduced motion", async () => {
    await prefer("reduce");
    const { host, toggle } = canvas();
    toggle("open");
    expect(switching()).toBe(null);
    await expect.poll(() => host.textContent).toContain("Pages");
    expect(newView()).toBeUndefined();
  });

  it("switches at once with Settings › Reduce motion on", async () => {
    await prefer("no-preference");
    document.documentElement.setAttribute("data-motion", "reduce");
    onTestFinished(() => document.documentElement.removeAttribute("data-motion"));
    const { host, toggle } = canvas();
    toggle("mode");
    expect(switching()).toBe(null);
    await expect.poll(() => host.textContent).toContain("Pages");
  });

  it("switches at once where view transitions are missing", async () => {
    Object.defineProperty(document, "startViewTransition", { value: undefined, configurable: true });
    onTestFinished(() => {
      delete (document as { startViewTransition?: unknown }).startViewTransition;
    });
    const { host, toggle } = canvas();
    toggle("open");
    expect(switching()).toBe(null);
    await expect.poll(() => host.textContent).toContain("Pages");
  });

  it("switches without the transition when the window draws no frame to capture the old view", async () => {
    await prefer("no-preference");
    // A window behind another on macOS: the transition starts, but never captures, so never updates.
    // Motion allowed and the page visible, as in that window (a runner's own settings could
    // otherwise switch without a transition at all).
    Object.defineProperty(document, "visibilityState", { value: "visible", configurable: true });
    const skipped: boolean[] = [];
    const never = new Promise<undefined>(() => undefined);
    Object.defineProperty(document, "startViewTransition", {
      value: () => ({
        ready: never,
        finished: never,
        updateCallbackDone: never,
        skipTransition: () => skipped.push(true),
      }),
      configurable: true,
    });
    onTestFinished(() => {
      delete (document as { startViewTransition?: unknown }).startViewTransition;
      delete (document as { visibilityState?: unknown }).visibilityState;
    });
    const { host, toggle } = canvas();
    toggle("open");
    await expect.poll(() => host.textContent, { timeout: 2000 }).toContain("Pages");
    expect([skipped, switching()]).toEqual([[true], null]);
  });
});

describe("useViewSwitch", () => {
  for (const motion of ["no-preference", "reduce"] as const) {
    it(`lands focus on the destination's heading after the switch (${motion})`, async () => {
      await prefer(motion);
      const store: { set?: (view: "home" | "document") => void } = {};
      const host = renderIn(<Screens store={store} />);
      store.set?.("home");
      await expect.poll(() => document.activeElement?.textContent).toBe("Open a PDF");
      expect(host.textContent).toBe("Open a PDF");
    });
  }

  it("keeps the old view for the captured frame, then shows the new one", async () => {
    await prefer("no-preference");
    const store: { set?: (view: "home" | "document") => void } = {};
    const host = renderIn(<Screens store={store} />);
    // Each value the root's attribute takes, from the moment the store changes.
    const kinds: (string | null)[] = [];
    const observer = new MutationObserver(() => kinds.push(switching()));
    observer.observe(document.documentElement, { attributes: true, attributeFilter: ["data-view-switch"] });
    onTestFinished(() => observer.disconnect());
    store.set?.("home");
    await expect.poll(() => host.textContent).toBe("Open a PDF");
    await expect.poll(() => kinds).toEqual(["close", null]);
  });
});

describe("a switch of mode in the reader's shell", () => {
  it("switches the registry at once and cross-fades only the row, so a command acts in the new mode straight away", async () => {
    await prefer("no-preference");
    const entered: string[] = [];
    const modes = new ModeRegistry();
    modes.register({ id: "read", title: "Read", toolbar: () => <p>Read tools</p> });
    modes.register({
      id: "comment",
      title: "Comment",
      enter: () => entered.push("comment"),
      toolbar: () => <p>Comment tools</p>,
    });
    modes.switchTo("read");
    const host = renderIn(
      <ReaderShell layout={new ShellLayout()} modes={modes} topBar={<header />}>
        <div />
      </ReaderShell>,
    );
    await expect.poll(() => host.textContent).toContain("Read tools");
    modes.switchTo("comment");
    // A command that switches and then picks a tool finds the new mode entered.
    expect([modes.getState().current, entered]).toEqual(["comment", ["comment"]]);
    await expect.poll(() => pseudoAnimations().get("::view-transition-new(paper-mode-row)")).toBeDefined();
    await expect.poll(() => host.textContent).toContain("Comment tools");
  });

  it("leaves a running close alone when the closing document's mode leaves the registry", async () => {
    await prefer("no-preference");
    const modes = new ModeRegistry();
    modes.register({ id: "read", title: "Read", toolbar: () => <p>Read tools</p> });
    const unregister = modes.register({ id: "edit", title: "Edit", toolbar: () => <p>Edit tools</p> });
    modes.switchTo("edit");
    const host = renderIn(
      <ReaderShell layout={new ShellLayout()} modes={modes} topBar={<header />}>
        <div />
      </ReaderShell>,
    );
    await expect.poll(() => host.textContent).toContain("Edit tools");
    const kinds: (string | null)[] = [];
    const observer = new MutationObserver(() => kinds.push(switching()));
    observer.observe(document.documentElement, { attributes: true, attributeFilter: ["data-view-switch"] });
    onTestFinished(() => observer.disconnect());
    // The document closes: its switch starts, then its Edit mode goes, and Read is current again.
    switchView(unregister, "close");
    await expect.poll(() => host.textContent).toContain("Read tools");
    await expect.poll(switching).toBe(null);
    expect(kinds).toEqual(["close", null]);
  });
});
