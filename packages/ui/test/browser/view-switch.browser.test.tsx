// View switches (docs/guidelines/motion.md §3): switchView runs a view change inside a same-document
// view transition of its kind, within duration-view, with the root left out of the capture so the
// rest of the page stays live and takes clicks; useViewSwitch does the same for a change a store
// makes. Under reduced motion (the system's or Settings' data-motion) and where view transitions
// are missing, the switch is a plain update. Focus lands where it would without a transition.

import { MOTION } from "@laminapdf/tokens";
import { useEffect, useRef, useState } from "react";
import { afterEach, describe, expect, it, onTestFinished } from "vitest";
import { commands } from "vitest/browser";
import { switchView, useViewSwitch, type ViewSwitchKind } from "../../src/index.ts";
import { cleanup, renderIn } from "./render.tsx";

/** What a test presses: the switch between the canvas's two views. */
interface Control {
  toggle: (kind: ViewSwitchKind) => void;
}

/** The reader's canvas, showing the home screen or the pages, with a button outside it. */
function Canvas({ control, onOutside }: { control: Control; onOutside?: () => void }) {
  const [pages, setPages] = useState(false);
  control.toggle = (kind) => switchView(() => setPages((shown) => !shown), kind);
  return (
    <>
      <button type="button" onClick={onOutside}>
        Outside
      </button>
      <main className="paper-reader-canvas" style={{ position: "relative", blockSize: "200px" }}>
        {pages ? <p>Pages</p> : <h1>Home</h1>}
      </main>
    </>
  );
}

/** The canvas, rendered, and its switch. */
function canvas(onOutside?: () => void): { host: HTMLElement; toggle: (kind: ViewSwitchKind) => void } {
  const control: Control = { toggle: () => {} };
  const host = renderIn(<Canvas control={control} {...(onOutside === undefined ? {} : { onOutside })} />);
  return { host, toggle: (kind) => control.toggle(kind) };
}

/** The running animations of the view transition's pseudo-elements, by pseudo-element. */
function pseudoAnimations(): Map<string, Animation> {
  return new Map(
    document.getAnimations().flatMap((a) => {
      const pseudo = (a.effect as KeyframeEffect | null)?.pseudoElement;
      return pseudo?.startsWith("::view-transition") ? [[pseudo, a] as const] : [];
    }),
  );
}

const newView = () => pseudoAnimations().get("::view-transition-new(paper-view)");

/** The two lengths of the first keyframe's translate in px ("16px 0px", or calc() in Firefox); [0, 0] without one. */
function from(animation: Animation): [number, number] {
  const [first] = (animation.effect as KeyframeEffect).getKeyframes();
  const lengths = [...String(first?.translate ?? "").matchAll(/(-?[\d.]+)px/g)].map((m) => Number(m[1]));
  return [lengths[0] ?? 0, lengths[1] ?? 0];
}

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
  it("brings a document in from the end of the line, and the home screen back from the start", async () => {
    await prefer("no-preference");
    const { host, toggle } = canvas();
    toggle("open");
    expect(switching()).toBe("open");
    await expect.poll(newView).toBeDefined();
    const opening = newView() as Animation;
    expect(opening.effect?.getTiming().duration).toBe(MOTION.view);
    expect(from(opening)).toEqual([16, 0]);
    expect(host.textContent).toContain("Pages");
    await opening.finished;
    await expect.poll(switching).toBe(null);
    toggle("close");
    await expect.poll(newView).toBeDefined();
    expect(from(newView() as Animation)).toEqual([-16, 0]);
    await expect.poll(() => host.textContent).toContain("Home");
  });

  it("brings a document in from the left in a right-to-left page", async () => {
    await prefer("no-preference");
    document.documentElement.dir = "rtl";
    onTestFinished(() => document.documentElement.removeAttribute("dir"));
    const { toggle } = canvas();
    toggle("open");
    await expect.poll(newView).toBeDefined();
    expect(from(newView() as Animation)).toEqual([-16, 0]);
  });

  it("raises the Reader toggle's column a little as it fades in", async () => {
    await prefer("no-preference");
    const { toggle } = canvas();
    toggle("reader");
    await expect.poll(newView).toBeDefined();
    expect(from(newView() as Animation)).toEqual([0, 8]);
  });

  it("captures only the canvas, so nothing else is frozen, and lets clicks through to the live page", async () => {
    await prefer("no-preference");
    let clicks = 0;
    const { toggle } = canvas(() => {
      clicks += 1;
    });
    toggle("open");
    await expect.poll(newView).toBeDefined();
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
});

describe("useViewSwitch", () => {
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
      <h1 ref={heading} tabIndex={-1}>
        Open a PDF
      </h1>
    );
  }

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
    store.set?.("home");
    await expect.poll(switching).toBe("close");
    await expect.poll(() => host.textContent).toBe("Open a PDF");
  });
});
