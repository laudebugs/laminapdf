// Renders an element as an app would: the stylesheet loaded, inside a theme, a direction and an
// optional density.

import "../../src/styles/index.css";
import type { ReactElement } from "react";
import { flushSync } from "react-dom";
import { createRoot, type Root } from "react-dom/client";
import { page, userEvent } from "vitest/browser";
import { type Density, DensityProvider } from "../../src/index.ts";

/** Where to render. */
export interface Setting {
  theme?: "light" | "dark" | "high-contrast";
  dir?: "ltr" | "rtl";
  density?: Density;
}

/** Renders `element` into a fresh host and returns the host. */
export function renderIn(element: ReactElement, { theme = "light", dir = "ltr", density }: Setting = {}): HTMLElement {
  const host = document.createElement("div");
  host.dataset.theme = theme;
  host.dir = dir;
  host.style.padding = "16px";
  host.style.background = "var(--paper-surface)";
  host.style.color = "var(--paper-text)";
  host.style.font = "var(--paper-type-body)";
  document.body.append(host);
  const root = createRoot(host);
  roots.push(root);
  flushSync(() =>
    root.render(density === undefined ? element : <DensityProvider density={density}>{element}</DensityProvider>),
  );
  return host;
}

const roots: Root[] = [];

/**
 * Waits for every running animation and transition on the page to finish: overlays fade in, so
 * axe measures their contrast once they have, and a box is measured at rest.
 */
export async function settled(): Promise<void> {
  // Two frames first: React Aria drops data-entering a frame after an overlay mounts, and only
  // then does its fade start.
  for (let i = 0; i < 2; i++) await new Promise(requestAnimationFrame);
  // An endless animation (an indeterminate progress bar) never finishes: only those that end.
  const ending = document
    .getAnimations()
    .filter((a) => a.effect?.getComputedTiming().endTime !== Number.POSITIVE_INFINITY);
  // A cancelled animation (its target changed) rejects: it has stopped all the same.
  await Promise.all(ending.map((a) => a.finished.catch(() => undefined)));
}

/**
 * What `read` finds on the first element matching `selector` the moment it is marked data-exiting.
 * Call it before the key or click that closes the element: a runner's keypress can take longer
 * than a short exit, which then has ended, and the element gone, by the time the await returns.
 */
export function exitOf<T>(selector: string, read: (element: HTMLElement) => T): Promise<T> {
  return new Promise((resolve) => {
    new MutationObserver((_, observer) => {
      const element = document.querySelector<HTMLElement>(`${selector}[data-exiting]`);
      if (element === null) return;
      observer.disconnect();
      resolve(read(element));
    }).observe(document.body, { subtree: true, attributes: true, attributeFilter: ["data-exiting"] });
  });
}

/** Unmounts every rendered element, so overlays undo what they did to the page, then removes the hosts. */
export function cleanup(): void {
  for (const root of roots.splice(0)) flushSync(() => root.unmount());
  document.body.replaceChildren();
}

/** The host's interactive elements: what a pointer or keyboard can reach. */
export function targets(host: HTMLElement): HTMLElement[] {
  return [
    ...host.querySelectorAll<HTMLElement>(
      "button, a[href], [role=link], [role=tab], input:not([type=checkbox]):not([type=radio]), textarea, label:has(input)",
    ),
  ];
}

/** The first element under `host` that matches `selector`. */
export const get = (host: HTMLElement, selector: string) => host.querySelector(selector) as HTMLElement;

/** Every element under `host` that matches `selector`. */
export const all = (host: HTMLElement, selector: string) => [...host.querySelectorAll<HTMLElement>(selector)];

/** The element with keyboard focus. */
export const focused = () => document.activeElement as HTMLElement;

/** `text` as a regular expression that matches it literally. */
const literally = (text: string) => text.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");

/**
 * The button of the select labelled `field`. React Aria names it by the chosen option and then
 * the label ("A4 Size"), so the name ends with the label, after a space or at the start. Unlike
 * the web e2e's, it needn't also check `aria-haspopup`: each test renders one component, and a
 * second button whose name ends the same way makes the locator fail as ambiguous, not click it.
 */
export const selectButton = (field: string) =>
  page.getByRole("button", { name: new RegExp(`(^|\\s)${literally(field)}$`) });

/**
 * Opens the select labelled `field` and clicks the option named `option`, as a person does with
 * the mouse. It replaces the browser tests' `selectOptions`, which works only on a native select.
 */
export async function selectOption(field: string, option: string | RegExp): Promise<void> {
  await userEvent.click(selectButton(field));
  await userEvent.click(page.getByRole("option", { name: option, exact: true }));
}
