// The feel of the shared controls and panels (docs/guidelines/motion.md §4, §5): buttons, toggles
// and swatches shrink a little while pressed, at once, and grow back on release, but not under
// reduced motion; the docked rail slides in and out at its width while it takes no input as it
// leaves, and leaves at once when its document closes; a loading panel shows still skeletons that
// fade in after a moment, with one status outside them, mounted across loading and loaded.

import { type ReactNode, useState } from "react";
import { flushSync } from "react-dom";
import { afterEach, describe, expect, it, onTestFinished } from "vitest";
import { commands, userEvent } from "vitest/browser";
import { Button, IconButton, LeftRail, RecentList, ShellLayout, SwatchGroup, ToolToggle } from "../../src/index.ts";
import { cleanup, get, renderIn, settled } from "./render.tsx";

afterEach(cleanup);

const style = (el: Element) => getComputedStyle(el);

/** Holds Space down on `el` (React Aria presses on key down) until the returned function lets go. */
async function pressDown(el: HTMLElement): Promise<() => Promise<void>> {
  el.focus();
  await userEvent.keyboard("{Space>}");
  return async () => {
    await userEvent.keyboard("{/Space}");
  };
}

/** Pins the system's motion preference for one test. */
async function prefer(value: "reduce" | "no-preference"): Promise<void> {
  await commands.reducedMotion(value);
  onTestFinished(() => commands.reducedMotion(null));
}

const noop = () => {};

describe("press feedback", () => {
  const controls = {
    button: () => get(renderIn(<Button>Save</Button>), "button"),
    "icon button": () => get(renderIn(<IconButton icon="close" label="Close" onPress={noop} />), "button"),
    "tool toggle": () => get(renderIn(<ToolToggle icon="pen">Pen</ToolToggle>), "button"),
    swatch: () =>
      get(
        renderIn(
          <SwatchGroup
            label="Colour"
            swatches={[{ id: "yellow", label: "Yellow", color: "annotation-yellow" }]}
            value="yellow"
            onChange={noop}
          />,
        ),
        "button",
      ),
  };

  for (const [name, render] of Object.entries(controls)) {
    it(`shrinks a ${name} at once while it is held, and lists scale for its release`, async () => {
      await prefer("no-preference");
      const control = render();
      expect(style(control).transitionProperty).toContain("scale");
      const lift = await pressDown(control);
      expect(control.hasAttribute("data-pressed")).toBe(true);
      // No transition while pressed: the scale is there on the next style read.
      expect(style(control).scale).toBe("0.96");
      await lift();
      expect(control.hasAttribute("data-pressed")).toBe(false);
      expect(style(control).transitionProperty).toContain("scale");
    });
  }

  it("keeps a pressed control its size under the system's reduced motion", async () => {
    await prefer("reduce");
    const control = controls.button();
    const lift = await pressDown(control);
    expect(["1", "none"]).toContain(style(control).scale);
    await lift();
  });

  it("keeps a pressed control its size with Settings › Reduce motion on", async () => {
    await prefer("no-preference");
    document.documentElement.setAttribute("data-motion", "reduce");
    onTestFinished(() => document.documentElement.removeAttribute("data-motion"));
    const control = controls.button();
    const lift = await pressDown(control);
    expect(["1", "none"]).toContain(style(control).scale);
    await lift();
  });

  it("leaves a disabled button its size", async () => {
    await prefer("no-preference");
    const control = get(renderIn(<Button isDisabled>Save</Button>), "button");
    expect(style(control).scale).not.toBe("0.96");
  });
});

/** The docked rail's one tab. */
const TABS = [{ id: "pages", label: "Pages", panel: "Pages" }];

/** The document a `RailOfDocument` shows tabs for: `close` closes it, taking the tabs away. */
interface DocumentOfRail {
  close: () => void;
}

/** A rail whose tabs go when its document closes, as the reader's do. */
function RailOfDocument({ layout, document }: { layout: ShellLayout; document: DocumentOfRail }): ReactNode {
  const [tabs, setTabs] = useState<typeof TABS>(TABS);
  // setTabs is the same function on every render, so any render may hand it to the test.
  document.close = () => setTabs([]);
  return <LeftRail layout={layout} tabs={tabs} />;
}

describe("the docked rail", () => {
  /** The rail's running transitions' properties, recorded the moment it is marked leaving. */
  function recordExit(host: HTMLElement): () => { inert: boolean; properties: string[] } | undefined {
    let seen: { inert: boolean; properties: string[] } | undefined;
    const observer = new MutationObserver(() => {
      const rail = host.querySelector(".paper-left-rail[data-exiting]");
      if (rail === null || seen !== undefined) return;
      // The exit's transitions start at the next style read.
      style(rail).opacity;
      const properties = rail
        .getAnimations()
        .filter((a): a is CSSTransition => a instanceof CSSTransition)
        .map((a) => a.transitionProperty)
        .sort();
      seen = { inert: (rail as HTMLElement).inert, properties };
    });
    observer.observe(host, { subtree: true, attributes: true, attributeFilter: ["data-exiting"] });
    onTestFinished(() => observer.disconnect());
    return () => seen;
  }

  it("slides and fades in, then out at its width, taking no input as it leaves", async () => {
    await prefer("no-preference");
    const layout = new ShellLayout();
    const host = renderIn(<LeftRail layout={layout} tabs={TABS} />);
    const exit = recordExit(host);
    layout.toggleRail();
    await expect.poll(() => host.querySelector(".paper-left-rail")).not.toBe(null);
    const rail = get(host, ".paper-left-rail");
    await expect
      .poll(() =>
        rail
          .getAnimations()
          .filter((a): a is CSSTransition => a instanceof CSSTransition)
          .map((a) => a.transitionProperty)
          .sort(),
      )
      .toEqual(["opacity", "translate"]);
    await settled();
    layout.toggleRail();
    await expect.poll(exit).toEqual({ inert: true, properties: ["opacity", "translate"] });
    await expect.poll(() => host.querySelector(".paper-left-rail")).toBe(null);
  });

  it("leaves at once, with no exit, when its document closes", async () => {
    await prefer("no-preference");
    const layout = new ShellLayout();
    const document: DocumentOfRail = { close: () => {} };
    const host = renderIn(<RailOfDocument layout={layout} document={document} />);
    const exit = recordExit(host);
    layout.toggleRail();
    await expect.poll(() => host.querySelector(".paper-left-rail")).not.toBe(null);
    await settled();
    flushSync(document.close);
    expect(host.querySelector(".paper-left-rail")).toBe(null);
    expect(exit()).toBeUndefined();
  });

  it("only fades under reduced motion", async () => {
    await prefer("reduce");
    const layout = new ShellLayout();
    const host = renderIn(<LeftRail layout={layout} tabs={TABS} />);
    const exit = recordExit(host);
    layout.toggleRail();
    await expect.poll(() => host.querySelector(".paper-left-rail")).not.toBe(null);
    await settled();
    layout.toggleRail();
    await expect.poll(exit).toEqual({ inert: true, properties: ["opacity"] });
  });
});

/** The Recent list while storage is read, until `control.done` says it has been. */
function LoadingRecent({ control }: { control: { done?: () => void } }) {
  const [loading, setLoading] = useState(true);
  control.done = () => setLoading(false);
  return <RecentList entries={[]} onOpen={noop} onClear={noop} loading={loading} />;
}

describe("skeletons", () => {
  const statuses = () => [...document.querySelectorAll('[role="status"]')];

  it("stand in for the Recent list with one status outside them, which empties once it loads", async () => {
    await prefer("no-preference");
    const control: { done?: () => void } = {};
    const host = renderIn(<LoadingRecent control={control} />);
    expect(statuses()).toHaveLength(1);
    const [status] = statuses();
    await expect.poll(() => status?.textContent).toBe("Loading recent files");
    expect(status?.closest('[aria-busy="true"], [aria-hidden="true"]')).toBe(null);
    const placeholder = get(host, ".paper-skeletons");
    expect(placeholder.getAttribute("aria-hidden")).toBe("true");
    expect(placeholder.getAttribute("aria-busy")).toBe("true");
    expect(placeholder.querySelectorAll(".paper-skeleton").length).toBeGreaterThan(1);
    // The same region, kept mounted, says nothing once the list is read.
    control.done?.();
    await expect.poll(() => host.querySelector(".paper-skeletons")).toBe(null);
    expect(statuses()).toEqual([status]);
    await expect.poll(() => status?.textContent).toBe("");
  });

  it("fade in after a moment and never move or loop", async () => {
    await prefer("reduce");
    const host = renderIn(<RecentList entries={[]} onOpen={noop} onClear={noop} loading />);
    const placeholder = get(host, ".paper-skeletons");
    const animations = placeholder.getAnimations({ subtree: true });
    expect(animations.length).toBeLessThanOrEqual(1);
    for (const animation of animations) {
      const timing = animation.effect?.getComputedTiming();
      expect(timing?.iterations).toBe(1);
      const keyframes = (animation.effect as KeyframeEffect).getKeyframes();
      expect(
        keyframes
          .flatMap((k) => Object.keys(k))
          .filter((p) => !["offset", "easing", "composite", "computedOffset", "opacity"].includes(p)),
      ).toEqual([]);
    }
  });
});
