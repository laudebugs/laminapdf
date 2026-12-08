// Writing to elements that stay from one frame to the next: only a value that differs from what
// was written last is written again. Writing a value an element already has still counts as a DOM
// change, and Edit mode's overlay redraws on every pointer move, so the values are compared here,
// in JavaScript, before anything is written. The last attribute and style values are kept beside
// the element rather than read back from it, because a style read back comes out normalised ("0 0"
// as "0px 0px"); so an attribute or style written here must only ever be written here, or the kept
// value goes stale. `hidden` and text are compared with the element itself, which keeps them as set.

/** The SVG namespace, for `createElementNS`. */
export const SVG_NS = "http://www.w3.org/2000/svg";

/** What was last written to each element, by attribute name or by `style:` and the property name. */
const written = new WeakMap<Element, Map<string, string>>();

/** Writes `value` to `key` of `element` with `write`, unless it was the last value written there. */
function writeIfChanged(element: Element, key: string, value: string, write: () => void): boolean {
  let values = written.get(element);
  if (values === undefined) {
    values = new Map();
    written.set(element, values);
  }
  if (values.get(key) === value) return false;
  values.set(key, value);
  write();
  return true;
}

/** Sets the attribute `name` of `element` to `value`; whether it changed. */
export function writeAttribute(element: Element, name: string, value: string): boolean {
  return writeIfChanged(element, name, value, () => element.setAttribute(name, value));
}

/** Sets the CSS `property` (as written in CSS: `font-size`) of `element` to `value`; whether it changed. */
export function writeStyle(element: HTMLElement, property: string, value: string): boolean {
  return writeIfChanged(element, `style:${property}`, value, () => element.style.setProperty(property, value));
}

/** Sets each CSS property of `styles` on `element` (see `writeStyle`); whether any changed. */
export function writeStyles(element: HTMLElement, styles: Readonly<Record<string, string>>): boolean {
  let changed = false;
  for (const [property, value] of Object.entries(styles)) {
    if (writeStyle(element, property, value)) changed = true;
  }
  return changed;
}

/** Shows or hides `element` with its `hidden` property, unless it is already so. */
export function writeHidden(element: HTMLElement, hidden: boolean): void {
  if (element.hidden !== hidden) element.hidden = hidden;
}

/** Sets the text of `element`, unless it already says it. */
export function writeText(element: HTMLElement, text: string): void {
  if (element.textContent !== text) element.textContent = text;
}

/** An SVG shape to draw: its tag and its attributes. */
export interface Shape {
  readonly tag: "path" | "polygon" | "polyline" | "line" | "ellipse";
  readonly attributes: Readonly<Record<string, string>>;
}

/**
 * One part of an SVG overlay (the frame, the guides, a draft…): a group whose shapes are kept from
 * frame to frame. Drawing it again with the same source does nothing; with another, each kept
 * shape changes only the attributes that differ, a shape of another tag replaces it, and shapes
 * no longer drawn are taken out, so the SVG holds only what shows.
 */
export class ShapeGroup {
  readonly #group: SVGGElement;
  /** What the shapes were last drawn from. */
  #source: unknown;
  /** False until the first draw, and again once forgotten: the next draw runs whatever its source. */
  #drawn = false;

  /** Adds the group to `svg`, after the groups already there: it paints over them. */
  constructor(svg: SVGSVGElement) {
    this.#group = document.createElementNS(SVG_NS, "g");
    svg.append(this.#group);
  }

  /**
   * Draws the shapes `make` gives for `source`, unless `source` is what was drawn last, which
   * holds while the views a controller passes keep their objects.
   */
  draw(source: unknown, make: () => readonly Shape[]): void {
    if (this.#drawn && source === this.#source) return;
    this.#source = source;
    this.#drawn = true;
    const shapes = make();
    const kept = [...this.#group.children];
    shapes.forEach((shape, i) => {
      const element = this.#kept(kept[i], shape.tag);
      for (const [name, value] of Object.entries(shape.attributes)) writeAttribute(element, name, value);
    });
    for (const extra of kept.slice(shapes.length)) extra.remove();
  }

  /** Draws the next frame whatever its source: the page's size or turn changed what the same view looks like. */
  forget(): void {
    this.#drawn = false;
  }

  /** `element` if it is a `tag`, or a new `tag` in its place (or at the end, without one). */
  #kept(element: Element | undefined, tag: Shape["tag"]): Element {
    if (element?.localName === tag) return element;
    const made = document.createElementNS(SVG_NS, tag);
    if (element === undefined) this.#group.append(made);
    else element.replaceWith(made);
    return made;
  }
}
