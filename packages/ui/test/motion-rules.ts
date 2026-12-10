// The motion and state rules of design language §7.0 and docs/guidelines/motion.md, checked in
// every stylesheet the apps and sites ship: durations, easings and the action cursors come from
// tokens, and a duration token is 300 ms at most; no transition names `all`; nothing transitions
// or animates size or layout; and `:hover` only inside `@media (hover: hover)`, since a tap leaves
// plain `:hover` on.
// What breaks a rule today is listed in motion-baseline.json, which only shrinks: a new
// offender fails, and so does a listed one that is gone (remove it from the list).

import { readdirSync, readFileSync } from "node:fs";
import { MOTION } from "@laminapdf/tokens";

const ROOT = new URL("../../../", import.meta.url);
/** The folders whose CSS (and Astro `<style>` blocks) people see. */
const DIRS = [
  "packages/ui/src/",
  "packages/site-kit/src/",
  "apps/web/src/",
  "apps/desktop/src/",
  "apps/docs/src/",
  "apps/site/src/",
];

type Kind = "duration" | "easing" | "cursor" | "transition-all" | "layout" | "slow" | "hover";

/** The longest a transition or a single animation may run, in ms (motion.md §2). */
const LONGEST_MS = 300;

/** Durations that are a loop's period, not one change's length: the indeterminate progress bar's. */
const LOOPS = new Set(["progress-cycle"]);

/**
 * Properties that change an element's size or place in the layout, which motion never animates:
 * `width`, `max-block-size`, `margin-inline`, `inset-inline-start`, `gap`, `grid-template-columns`.
 */
const LAYOUT =
  /^(?:(?:min-|max-)?(?:width|height|inline-size|block-size)|(?:margin|padding|inset)(?:-.+)?|top|right|bottom|left|font-size|line-height|(?:row-|column-)?gap|flex-basis|grid-template-.+)$/;

/** Each stylesheet's CSS, comments removed: `.css` files whole, `.astro` files' `<style>` blocks. */
export function sheets(): [string, string][] {
  return DIRS.flatMap((dir) =>
    readdirSync(new URL(dir, ROOT), { recursive: true, encoding: "utf8" })
      .map((f) => f.replaceAll("\\", "/"))
      .filter((f) => /\.(css|astro)$/.test(f) && !f.includes("generated"))
      .map((f): [string, string] => {
        const text = readFileSync(new URL(`${dir}${f}`, ROOT), "utf8");
        const css = f.endsWith(".astro")
          ? [...text.matchAll(/<style[^>]*>([\s\S]*?)<\/style>/g)].map((m) => m[1] ?? "").join("\n")
          : text;
        return [`${dir}${f}`, css.replace(/\/\*[\s\S]*?\*\//g, "")];
      }),
  );
}

/** Each declaration with the at-rules around it (`@media (hover: hover)` …) and its selector. */
export function declarations(css: string): { decl: string; selector: string; media: string[] }[] {
  const out: { decl: string; selector: string; media: string[] }[] = [];
  const stack: string[] = [];
  let buffer = "";
  for (const ch of css) {
    if (ch === "{") {
      stack.push(buffer.trim());
      buffer = "";
    } else if (ch === "}") {
      if (buffer.trim() !== "") out.push(...toDeclaration(buffer, stack));
      buffer = "";
      stack.pop();
    } else if (ch === ";") {
      out.push(...toDeclaration(buffer, stack));
      buffer = "";
    } else {
      buffer += ch;
    }
  }
  return out;
}

/** `buffer` as a declaration, with its selector and the at-rules around it; none if it isn't one. */
function toDeclaration(buffer: string, stack: string[]) {
  const decl = buffer.trim();
  if (decl === "" || !decl.includes(":")) return [];
  const selector = [...stack].reverse().find((s) => !s.startsWith("@")) ?? "";
  return [{ decl, selector, media: stack.filter((s) => s.startsWith("@")) }];
}

type Found = [Kind, string][];

/** Literal durations in a transition or animation (0, 0s and 0ms are no time, so they pass). */
function durations(name: string, value: string): Found {
  if (!/^(transition|animation)(-duration|-delay)?$/.test(name)) return [];
  return [...value.matchAll(/(?<![\w-])(\d*\.?\d+)m?s\b/g)]
    .filter((m) => Number(m[1]) !== 0)
    .map((m): [Kind, string] => ["duration", `${name}: ${m[0]}`]);
}

/** Easings written in place: `ease`, its variants and `cubic-bezier()` (`linear` and `steps()` pass). */
function easings(name: string, value: string): Found {
  if (!/^(transition|animation)(-timing-function)?$/.test(name)) return [];
  return [...value.matchAll(/cubic-bezier\(|(?<![\w-])ease(?:-in-out|-in|-out)?(?![\w-])/g)].map(
    (m): [Kind, string] => ["easing", `${name}: ${m[0]}`],
  );
}

/** The action, disabled, pending and drag cursors written in place, not read from their tokens. */
function cursors(name: string, value: string): Found {
  const keyword = value.replace(/\s*!important$/, "");
  return name === "cursor" && /^(pointer|default|progress|grab|grabbing)$/.test(keyword) ? [["cursor", keyword]] : [];
}

/** The comma-separated items of a value, outside parentheses. */
function items(value: string): string[] {
  const out: string[] = [];
  let depth = 0;
  let current = "";
  for (const ch of value) {
    if (ch === "(") depth++;
    if (ch === ")") depth--;
    if (ch === "," && depth === 0) {
      out.push(current.trim());
      current = "";
    } else {
      current += ch;
    }
  }
  return [...out, current.trim()];
}

/** The properties a transition names, from `transition-property` or the shorthand's items. */
function transitioned(name: string, value: string): string[] {
  if (name === "transition-property") return items(value);
  if (name !== "transition") return [];
  // A shorthand item names its property first: `opacity 120ms ease`.
  return items(value).flatMap((item) => {
    const property = item.split(/\s+/).find((word) => /^-?[a-z][\w-]*$/.test(word));
    return property === undefined ? [] : [property];
  });
}

/** A transition of a property that moves layout (keyframes are checked where they are declared). */
function layout(name: string, value: string): Found {
  return transitioned(name, value)
    .filter((property) => LAYOUT.test(property))
    .map((property): [Kind, string] => ["layout", `${name}: ${property}`]);
}

/**
 * A duration token over LONGEST_MS used as a transition's or an animation's length: the first time
 * in each item of a shorthand (the second is a delay), or every one in a `-duration` list.
 */
function slow(name: string, value: string): Found {
  if (!/^(transition|animation)(-duration)?$/.test(name)) return [];
  const lengths = items(value).flatMap((item) => {
    const times = [...item.matchAll(/var\(--paper-duration-([\w-]+)\)/g)].map((m) => m[1] ?? "");
    // A shorthand's first time is its length; a later one is a delay.
    return name.endsWith("-duration") ? times : times.slice(0, 1);
  });
  return (
    lengths
      // The cast is safe: a token MOTION doesn't have reads as undefined, then 0.
      .filter((token) => !LOOPS.has(token) && (MOTION[token as keyof typeof MOTION] ?? 0) > LONGEST_MS)
      .map((token): [Kind, string] => ["slow", `${name}: duration-${token}`])
  );
}

function transitionAll(name: string, value: string): Found {
  return /^transition(-property)?$/.test(name) && /(?:^|[\s,])all(?:[\s,]|$)/.test(value)
    ? [["transition-all", `${name}: ${value}`]]
    : [];
}

/** `@media (hover: hover) and (pointer: fine)`, the guard §7.0 asks of a raw `:hover`: both
    features, and neither negated. */
function hoverGuard(media: string): boolean {
  return /\(\s*hover:\s*hover\s*\)/.test(media) && /\(\s*pointer:\s*fine\s*\)/.test(media) && !/\bnot\b/.test(media);
}

/** Every break of a rule in `css`, as `kind: what`; a hover selector once, however many declarations. */
export function offences(css: string): Found {
  const found: Found = [];
  const hovers = new Set<string>();
  for (const { decl, selector, media } of declarations(css)) {
    const [prop = "", ...rest] = decl.split(":");
    const name = prop.trim();
    const value = rest.join(":").trim();
    found.push(
      ...durations(name, value),
      ...easings(name, value),
      ...cursors(name, value),
      ...transitionAll(name, value),
      ...layout(name, value),
      ...slow(name, value),
    );
    // A keyframe (from, to, 50%) inside @keyframes: what it sets is what animates.
    const keyframes = media.find((m) => m.startsWith("@keyframes"));
    if (keyframes !== undefined && LAYOUT.test(name)) found.push(["layout", `${keyframes}: ${name}`]);
    const guarded = media.some(hoverGuard);
    const shown = selector.replace(/\s+/g, " ");
    if (selector.includes(":hover") && !guarded && !hovers.has(shown)) {
      hovers.add(shown);
      found.push(["hover", shown]);
    }
  }
  return found;
}
