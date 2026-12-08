// What the inspector shows of the selected object (Paper A01, A02), and what each of its fields
// does: one change, one op, one undo step. Apart from the DOM, so the facts it reads off an object
// (its position, its colour, the font note) can be tested in Node.

import { formatBytes, type SystemFont } from "@laminapdf/ui";
import type {
  ContentChoice,
  ContentFontOption,
  ContentGeometry,
  ContentImageFields,
  ContentInspectorProps,
  ContentShapeFields,
} from "@laminapdf/ui/editing";
import {
  CONTENT_COLOURS,
  type ContentColour,
  type ContentPaint,
  type CustomColour,
  isCustomColour,
  laterMessage,
} from "@laminapdf/ui/editing";
import { COMPUTER_FONT, type ContentController } from "./controller.ts";
import { fallbackChain } from "./fonts/fallback.ts";
import { covers } from "./fonts/ranges.ts";
import { type FontChoice, MAX_FONT_BYTES } from "./fonts/registry.ts";
import { boxOf, isSkewed, reshaped, sizeOf } from "./geometry.ts";
import type { Item } from "./objects.ts";
import { nameOf } from "./objects.ts";
import { colour, type Rgb, rgbOf, strokeOf, textOf } from "./ops.ts";
import type { Look } from "./text-look.ts";

/** The content colour nearest `rgb`, when one is close (a colour this reader wrote). */
export function colourIdOf(rgb: Rgb | undefined, tolerance = 0.03): ContentColour | undefined {
  if (rgb === undefined) return undefined;
  let best: { id: ContentColour; distance: number } | undefined;
  for (const c of CONTENT_COLOURS) {
    const distance = Math.hypot(c.rgb[0] - rgb[0], c.rgb[1] - rgb[1], c.rgb[2] - rgb[2]);
    if (best === undefined || distance < best.distance) best = { id: c.id, distance };
  }
  return best !== undefined && best.distance < tolerance ? best.id : undefined;
}

/** A content colour's value. */
export function rgbOfColour(id: ContentColour): Rgb {
  return CONTENT_COLOURS.find((c) => c.id === id)?.rgb ?? CONTENT_COLOURS[0].rgb;
}

/** How near a colour must be to a palette colour, per channel and as a share of full scale, to be shown as it: a byte's rounding, not a different colour. */
const SAME_COLOUR = 0.001;

/** The colour of `rgb` as the swatches hold it: a palette colour when it is that colour, else the colour itself as hex. */
export function paintOf(rgb: Rgb | undefined): ContentPaint | undefined {
  if (rgb === undefined) return undefined;
  return colourIdOf(rgb, SAME_COLOUR) ?? hexOf(rgb);
}

/** The value of a palette colour or of one the person chose. */
export function rgbOfPaint(paint: ContentPaint): Rgb {
  if (!isCustomColour(paint)) return rgbOfColour(paint);
  const channel = (at: number) => Number.parseInt(paint.slice(at, at + 2), 16) / 255;
  return [channel(1), channel(3), channel(5)];
}

/** `rgb` as `#rrggbb`. */
function hexOf(rgb: Rgb): CustomColour {
  const part = (v: number) =>
    Math.round(Math.min(1, Math.max(0, v)) * 255)
      .toString(16)
      .padStart(2, "0");
  return `#${part(rgb[0])}${part(rgb[1])}${part(rgb[2])}`;
}

/** The characters of `text` that `font` lacks, each once, at most `limit`. */
export function lacking(font: FontChoice | undefined, text: string, limit = 6): string[] {
  if (font === undefined) return [];
  const out: string[] = [];
  for (const character of new Set([...text])) {
    const code = character.codePointAt(0) ?? 0;
    if (code <= 0x20 || covers(font.coverage, code)) continue;
    out.push(character);
    if (out.length === limit) break;
  }
  return out;
}

/** The font select's options for a controller, and what they were made from. */
interface FontOptionsMade {
  /** The controller's `known` and its registry's `version` when they were made. */
  readonly known: number;
  readonly version: number;
  readonly options: readonly ContentFontOption[];
  /** `options` with "Other font in the file" first, for text in a font the select doesn't list. */
  readonly withFileFont: readonly ContentFontOption[];
}

/** The options last made for each controller: an inspector is drawn far more often than its fonts change. */
const madeOptions = new WeakMap<ContentController, FontOptionsMade>();

/**
 * The fonts the select offers, with what fetching a bundled one costs, then the computer's; made
 * again only when the session learns of fonts (`known`: the computer's list came, a face of it was
 * picked) or its registry changes (`version`).
 */
export function fontOptions(controller: ContentController, current: string | undefined): readonly ContentFontOption[] {
  // Asks for the computer's list the first time, which bumps `known` once it comes.
  const computerFaces = controller.computerFonts();
  const known = controller.getState().known;
  const version = controller.registry.version;
  let made = madeOptions.get(controller);
  if (made === undefined || made.known !== known || made.version !== version) {
    const options = sessionAndComputerOptions(controller, computerFaces);
    made = {
      known,
      version,
      options,
      withFileFont: [{ id: "file", label: laterMessage("inspector.font.other") }, ...options],
    };
    madeOptions.set(controller, made);
  }
  return current === undefined ? made.withFileFont : made.options;
}

/** The session's fonts, with the computer's after the bundled ones and before the files the user added (Paper A01). */
function sessionAndComputerOptions(
  controller: ContentController,
  computerFonts: readonly SystemFont[],
): ContentFontOption[] {
  const registry = controller.registry;
  const computerChoices = computerOptions(controller, computerFonts);
  const listed = new Set(computerChoices.map((option) => option.id));
  // A font picked from the computer is listed there; while the list is missing, among the session's.
  const session = registry.selectable().filter((font) => font.source !== "system" || !listed.has(font.id));
  const options: ContentFontOption[] = session.map((font) => {
    const pending = registry.toFetch([font.id]).length > 0;
    return {
      id: font.id,
      label: font.family,
      ...(pending && font.bytes !== undefined && font.bytes > 100_000
        ? { note: laterMessage("content.font.download", { size: formatBytes(font.bytes) }) }
        : {}),
    };
  });
  const added = session.findIndex((font) => font.source === "added");
  options.splice(added === -1 ? options.length : added, 0, ...computerChoices);
  return options;
}

/** One option per family on the computer, under "On this Mac" or the like. */
function computerOptions(controller: ContentController, faces: readonly SystemFont[]): ContentFontOption[] {
  const group = laterMessage(`content.font.computer.${controller.computer}`);
  return familyFaces(faces).map((face) => {
    const refused = !face.embeddable
      ? laterMessage("content.fontRefused.not-embeddable")
      : face.size > MAX_FONT_BYTES
        ? laterMessage("content.fontRefused.too-big", { file: face.family })
        : undefined;
    return {
      id: controller.pickedComputerFont(face) ?? `${COMPUTER_FONT}${face.id}`,
      label: face.family,
      group,
      ...(refused === undefined ? {} : { note: refused, disabled: true }),
    };
  });
}

/** Whether `face` can be picked: its licence allows embedding, and it isn't too big to use. */
function usable(face: SystemFont): boolean {
  return face.embeddable && face.size <= MAX_FONT_BYTES;
}

/** Sorts family names: one collator for the whole list, rather than `localeCompare` making one per pair. */
const FAMILY_ORDER = new Intl.Collator();

/** Each family's regular face, or the usable one nearest it, by family name. */
export function familyFaces(faces: readonly SystemFont[]): SystemFont[] {
  const distance = (face: SystemFont) =>
    (usable(face) ? 0 : 10_000) + (face.italic ? 1000 : 0) + Math.abs(face.weight - 400);
  const best = new Map<string, SystemFont>();
  for (const face of faces) {
    const kept = best.get(face.family);
    if (kept === undefined || distance(face) < distance(kept)) best.set(face.family, face);
  }
  return [...best.values()].sort((a, b) => FAMILY_ORDER.compare(a.family, b.family));
}

/** The note under the font select: where the font is from, and what falls back. */
function fontNote(controller: ContentController, fontId: string | undefined, text: string): string | undefined {
  const font = fontId === undefined ? undefined : controller.registry.get(fontId);
  if (font === undefined) return undefined;
  const base = laterMessage(
    font.source === "standard"
      ? "content.font.standard"
      : font.source === "bundled"
        ? "content.font.bundled"
        : font.source === "system"
          ? "content.font.system"
          : "content.font.added",
  );
  const missing = lacking(font, text);
  if (missing.length === 0 || font.source === "standard" || controller.fonts().length < 2) return base;
  const next = fallbackChain(controller.fonts(), font.id, text).fonts[1];
  const name = next === undefined ? undefined : controller.registry.get(next)?.family;
  if (name === undefined) return base;
  return laterMessage("content.font.fallback", { characters: missing.map((c) => `“${c}”`).join(" "), font: name });
}

/** A choice over a value, applied by `set`. */
function choice<Value>(value: Value, onChange: (value: Value) => void): ContentChoice<Value> {
  return { value, onChange };
}

/** What the inspector needs besides the object. */
export interface InspectorOptions {
  readonly keepRatio: boolean;
  /** Changes when the session learns something a field shows (a font fetched, a picture placed), so the fields are made again. */
  readonly known: number;
  readonly locked: string | undefined;
  readonly addFont: (() => void) | undefined;
}

/** The inspector's props for `item`. */
export function inspectorProps(
  controller: ContentController,
  item: Item,
  options: InspectorOptions,
): ContentInspectorProps {
  const base: ContentInspectorProps = {
    title: laterMessage(`content.${nameOf(item)}` as "content.object.text"),
    context: laterMessage("content.context", { page: item.page + 1 }),
    geometry: geometryFields(controller, item, options.keepRatio),
    opacity: choice(Math.round(item.added.opacity * 100), (percent) => controller.change({ opacity: percent / 100 })),
    arrange: {
      onFront: () => controller.arrangeSelection("front"),
      onForward: () => controller.arrangeSelection("forward"),
      onBackward: () => controller.arrangeSelection("backward"),
      onBack: () => controller.arrangeSelection("back"),
    },
    onDuplicate: () => controller.duplicateSelection(),
    deleteLabel: laterMessage(`content.delete.${item.kind}`),
    onDelete: () => controller.deleteSelection(),
    ...(options.locked === undefined ? {} : { locked: options.locked }),
  };
  const spec = item.added.object;
  if (spec === undefined) return base;
  if ("text" in spec) return { ...base, text: textFields(controller, item, spec.text, options.addFont) };
  const alt = altFields(controller, item.added.alt as unknown as { text: string } | "decorative" | undefined);
  if ("shape" in spec) return { ...base, shape: shapeFields(controller, spec.shape), alt };
  // A page of another PDF has no picture file to replace or crop.
  return "image" in spec ? { ...base, image: imageFields(controller, item, spec.image.crop), alt } : { ...base, alt };
}

type GeometryChange = Parameters<ContentGeometry["onChange"]>[0];

/** What typing into X, Y or W of a text box does: it moves, or widens (its height follows its text). */
function changeTextBox(controller: ContentController, item: Item, g: ReturnType<typeof boxOf>, next: typeof g): void {
  const spec = item.added.object;
  const wider = next.width !== g.width && !isSkewed(item.frame) && spec !== undefined && "text" in spec;
  const frame = reshaped(item.frame, { x: next.x, y: next.y, width: next.width });
  void controller.setFrame(item, frame, wider ? "resize" : "move", wider ? next.width : undefined);
}

/** What typing into a field of any other object does. */
function changeObject(
  controller: ContentController,
  item: Item,
  change: GeometryChange,
  next: ReturnType<typeof boxOf>,
): void {
  const turned = change.rotate !== undefined;
  const resized = change.width !== undefined || change.height !== undefined;
  const step = turned ? "turn" : resized ? "resize" : "move";
  void controller.setFrame(item, reshaped(item.frame, next), step);
}

/** Position, size and turn: what the handles do, typed. */
function geometryFields(controller: ContentController, item: Item, keepRatio: boolean): ContentGeometry {
  const g = boxOf(item.frame);
  const skewed = isSkewed(item.frame);
  const onChange: ContentGeometry["onChange"] = (change) => {
    // A skewed object keeps its shape: only Position takes effect.
    const next = skewed ? { ...g, x: change.x ?? g.x, y: change.y ?? g.y } : { ...g, ...change };
    if (item.kind === "text") changeTextBox(controller, item, g, next);
    else changeObject(controller, item, skewed ? {} : change, next);
  };
  return {
    ...g,
    keepRatio,
    textBox: item.kind === "text",
    fixed: skewed,
    onChange,
    onKeepRatio: (keep) => controller.setKeepRatio(keep),
  };
}

/** A shape's fill and outline. */
function shapeFields(
  controller: ContentController,
  shape: Extract<NonNullable<Item["added"]["object"]>, { shape: unknown }>["shape"],
): ContentShapeFields {
  const { fill, stroke } = shape;
  const strokeRgb = (stroke === undefined ? undefined : rgbOf(stroke.color)) ?? rgbOfColour("ink");
  const outline = (change: Partial<{ color: Rgb; width: number; dash: "solid" | "dashed" | "dotted" }>) =>
    controller.change({
      stroke: strokeOf({ color: strokeRgb, width: stroke?.width ?? 1.5, dash: stroke?.dash ?? "solid", ...change }),
    });
  return {
    fill: choice(fill === undefined ? "none" : paintOf(rgbOf(fill)), (id) => {
      if (id !== undefined) controller.change({ fill: id === "none" ? null : colour(rgbOfPaint(id)) });
    }),
    stroke: choice(stroke === undefined ? "none" : paintOf(rgbOf(stroke.color)), (id) => {
      if (id === "none") controller.change({ stroke: null });
      else if (id !== undefined) outline({ color: rgbOfPaint(id) });
    }),
    dash: choice(stroke?.dash ?? "solid", (dash) => outline({ dash })),
    width: choice(stroke?.width ?? 1.5, (width) => outline({ width })),
  };
}

type Insets = { readonly left: number; readonly top: number; readonly right: number; readonly bottom: number };

/** `insets` with `edge` set to `points`, stopped a few points short of the opposite edge so the crop stays inside the picture. */
export function withInset(insets: Insets, edge: keyof Insets, points: number, width: number, height: number): Insets {
  const size = edge === "left" || edge === "right" ? width : height;
  const opposite = { left: "right", right: "left", top: "bottom", bottom: "top" } as const;
  return { ...insets, [edge]: Math.max(0, Math.min(points, size - 4 - insets[opposite[edge]])) };
}

/** The crop that cuts in by `insets` (points) from a `width` by `height` picture; null for none. */
export function cropOf(
  insets: { readonly left: number; readonly top: number; readonly right: number; readonly bottom: number },
  width: number,
  height: number,
): [number, number, number, number] | null {
  const crop: [number, number, number, number] = [
    insets.left / width,
    insets.top / height,
    1 - insets.right / width,
    1 - insets.bottom / height,
  ];
  return crop.every((v, i) => Math.abs(v - (i < 2 ? 0 : 1)) < 1e-9) ? null : crop;
}

/** A picture's file line and Replace. */
function imageFields(
  controller: ContentController,
  item: Item,
  crop: readonly [number, number, number, number] | undefined,
): ContentImageFields {
  const facts = controller.factsOf(item.id);
  const file =
    facts === undefined
      ? laterMessage("content.object.image")
      : laterMessage("content.file", {
          name: facts.name,
          width: facts.width,
          height: facts.height,
          type: laterMessage(facts.type === "image/png" ? "content.file.png" : "content.file.jpeg"),
        });
  const { width, height } = sizeOf(item.frame);
  const [x0, y0, x1, y1] = crop ?? [0, 0, 1, 1];
  const insets = { left: x0 * width, top: y0 * height, right: (1 - x1) * width, bottom: (1 - y1) * height };
  return {
    file,
    crop: {
      ...insets,
      onChange: (edge, points) =>
        controller.change({ crop: cropOf(withInset(insets, edge, points, width, height), width, height) }),
    },
    onReplace: () => void controller.pickImage(item),
    ...(facts?.smaller === true ? { note: laterMessage("content.image.small") } : {}),
  };
}

/** The alternative text fields: the text, or decoration. */
function altFields(controller: ContentController, alt: { text: string } | "decorative" | undefined) {
  const decorative = alt === "decorative";
  return {
    text: alt === undefined || decorative ? "" : alt.text,
    decorative,
    onText: (text: string) => controller.change({ alt: { text } as never }),
    onDecorative: (on: boolean) => controller.change({ alt: (on ? "decorative" : { text: "" }) as never }),
  };
}

/** A text box's fields. */
function textFields(
  controller: ContentController,
  item: Item,
  block: Extract<NonNullable<Item["added"]["object"]>, { text: unknown }>["text"],
  addFont: (() => void) | undefined,
) {
  const text = textOf(block);
  const known =
    controller.fontOf(item.id) ??
    ((["helvetica", "times", "courier"] as string[]).includes(block.fonts?.[0] ?? "") ? block.fonts?.[0] : undefined);
  const align = (block.align ?? "left") as Look["align"];
  const rgb = rgbOf(block.color) ?? rgbOfColour("ink");
  return textLook(controller, {
    fontId: known,
    size: block.size ?? 12,
    bold: block.runs.every((r) => r.bold === true),
    italic: block.runs.every((r) => r.italic === true),
    align,
    colour: paintOf(rgb),
    text,
    apply: (change) => void controller.changeText(change),
    addFont,
  });
}

/** The text fields over a look and what changes it: a text box's own, or the next new one's. */
export function textLook(
  controller: ContentController,
  look: {
    readonly fontId: string | undefined;
    readonly size: number;
    readonly bold: boolean;
    readonly italic: boolean;
    readonly align: Look["align"];
    readonly colour: ContentPaint | undefined;
    readonly text: string;
    readonly apply: (change: Partial<Look>) => void;
    readonly addFont: (() => void) | undefined;
    /**
     * The session's count of the fonts it knows (`known`), unread here: the font select's options change with it, so a call the
     * React Compiler memoises on its arguments is made again when it does.
     */
    readonly known?: number;
  },
) {
  return {
    font: {
      value: look.fontId ?? "file",
      options: fontOptions(controller, look.fontId),
      onChange: (id: string) => {
        if (id !== "file") void controller.chooseFont(id, (fontId) => look.apply({ fontId }));
      },
    },
    size: choice(look.size, (size) => look.apply({ size })),
    bold: choice(look.bold, (bold) => look.apply({ bold })),
    italic: choice(look.italic, (italic) => look.apply({ italic })),
    align: choice(look.align, (align) => look.apply({ align })),
    colour: choice(look.colour, (id) => id !== undefined && look.apply({ color: rgbOfPaint(id) })),
    fontNote: fontNote(controller, look.fontId, look.text),
    onInsertSymbol: () => controller.pickSymbol(true),
    ...(look.addFont === undefined ? {} : { onAddFont: look.addFont }),
  };
}
