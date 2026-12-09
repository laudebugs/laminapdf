// What the inspector shows of the objects the file already had (Paper A05): "Image", "n shapes"
// or "Text block", their position and size, Arrange, Delete, and for one picture Replace, Crop and
// alternative text. Apart from the DOM. Each field is one `EditContent` op through the controller.

import type { PaintSetting, PathDetails } from "@laminapdf/sdk";
import type {
  ContentChoice,
  ContentInspectorProps,
  ContentPointFields,
  ContentShapeFields,
  ContentVectorFields,
} from "@laminapdf/ui/editing";
import { type CONTENT_DASHES, type ContentPaint, laterMessage } from "@laminapdf/ui/editing";
import type { ContentController } from "./controller.ts";
import { paintOf, rgbOfPaint } from "./inspector-props.ts";
import { colour, rgbOf } from "./ops.ts";
import { type Original, type Picked, pickKind } from "./original.ts";

/** What the inspector needs besides the pick. */
export interface OriginalInspectorOptions {
  readonly keepRatio: boolean;
  /**
   * The controller's `revision`, which changes with the points and the paint the fields show. They
   * are read through `controller`, the same object while they change, so the React Compiler, which
   * memoises this call on its arguments, would keep stale fields without it; the function needn't read it.
   */
  readonly revision: number;
  readonly locked: string | undefined;
  /** The file claims PDF/UA, so a picture needs alternative text. */
  readonly needsAlt: boolean;
  /** The alternative text this session gave the picture, if any. */
  readonly altText: string;
}

/** The reason an object can't be changed, in words. */
function refusalText(reason: string): string {
  const known = new Set(["unsupported", "clipping-path"]);
  const why = known.has(reason)
    ? laterMessage(`content.original.readOnly.${reason as "unsupported"}`)
    : laterMessage("content.original.readOnly.other", { reason });
  return laterMessage("content.original.readOnly", { reason: why });
}

/** The crop's insets of one picture, as the inspector's fields hold them. */
function cropFields(
  controller: ContentController,
  image: Original,
): NonNullable<ContentInspectorProps["image"]>["crop"] {
  const [left, top, right, bottom] = controller.originals.cropOf(image) ?? [0, 0, 0, 0];
  const insets = { left, top, right, bottom };
  return {
    ...insets,
    onChange: (edge, points) => {
      const next = { ...insets, [edge]: points };
      void controller.originals.crop([next.left, next.top, next.right, next.bottom]);
    },
  };
}

/** The picture-only parts: Replace, Crop and alternative text. */
function pictureProps(
  controller: ContentController,
  image: Original,
  options: OriginalInspectorOptions,
): Pick<ContentInspectorProps, "image" | "alt"> {
  return {
    image: { onReplace: () => void controller.pickImage("picked"), crop: cropFields(controller, image) },
    ...(options.needsAlt
      ? {
          alt: {
            text: options.altText,
            decorative: false,
            help: laterMessage("content.original.alt.help"),
            ...(options.altText === "" ? { error: laterMessage("content.original.alt.error") } : {}),
            onText: (text: string) => void controller.setAlt(text),
          },
        }
      : {}),
  };
}

/** A fill or outline as the inspector's swatches hold it: a colour of the palette, `none`, or nothing for a colour they don't have. */
function swatchOf(setting: PaintSetting | undefined): ContentPaint | "none" | undefined {
  if (setting === undefined) return undefined;
  if (setting === "none") return "none";
  return paintOf(rgbOf(setting.colour));
}

/** The paint a swatch sets. */
function settingOf(choice: ContentPaint | "none" | undefined): PaintSetting | undefined {
  if (choice === undefined) return undefined;
  return choice === "none" ? "none" : { colour: colour(rgbOfPaint(choice)) };
}

/** The line pattern a path's dash lengths draw: none is solid, a zero-length dash is dots. */
function patternOf(dash: readonly number[]): (typeof CONTENT_DASHES)[number] {
  if (dash.length === 0) return "solid";
  return dash[0] === 0 ? "dotted" : "dashed";
}

/** Fill, outline, line and width of the one picked shape. */
function shapeProps(controller: ContentController, paint: PathDetails): ContentShapeFields {
  const originals = controller.originals;
  const choose = (which: "fill" | "stroke"): ContentChoice<ContentPaint | "none" | undefined> => ({
    value: swatchOf(paint[which]),
    onChange: (value) => {
      const setting = settingOf(value);
      if (setting !== undefined) void originals.setPaint({ [which]: setting });
    },
  });
  return {
    fill: choose("fill"),
    stroke: choose("stroke"),
    dash: { value: patternOf(paint.dash), onChange: (dash) => void originals.setPaint({ line: { dash } }) },
    width: { value: paint.lineWidth, onChange: (width) => void originals.setPaint({ line: { width } }) },
  };
}

/** Edit points, and what clips or masks the pick, with the way to release each. */
function vectorProps(controller: ContentController, pick: Picked): ContentVectorFields | undefined {
  const originals = controller.originals;
  const { clipped, masked } = originals.coverOf(pick);
  const one = pick.objects.length === 1 ? pick.objects[0] : undefined;
  const editable = one?.kind === "path";
  if (!editable && !clipped && !masked) return undefined;
  return {
    ...(editable ? { onEditPoints: () => void originals.editPoints() } : {}),
    ...(clipped
      ? { clipped: { note: laterMessage("content.shape.clipped"), onRelease: () => void originals.releaseClip() } }
      : {}),
    ...(masked
      ? { masked: { note: laterMessage("content.shape.masked"), onRelease: () => void originals.releaseMask() } }
      : {}),
  };
}

/** The point being edited, as the inspector's fields hold it. */
function pointProps(controller: ContentController, name: string): ContentPointFields | undefined {
  const originals = controller.originals;
  const info = originals.pointInfo();
  if (info === undefined) return undefined;
  return {
    title: laterMessage("content.points.title", { name, point: info.position, total: info.total }),
    x: info.anchor.at.x,
    y: info.anchor.at.y,
    onChange: (change) => void originals.setPointTo(change),
    kind: { value: info.anchor.kind, onChange: (kind) => void originals.setPointKind(kind) },
    onPrevious: () => originals.stepPoint("previous"),
    onNext: () => originals.stepPoint("next"),
    onAdd: () => void originals.addPointAfter(),
    onDelete: originals.canDeletePoint ? () => void originals.deletePoint() : undefined,
    leastNote: laterMessage("content.points.least"),
    onDone: () => originals.donePoints(),
  };
}

/** The name of the action that deletes the pick: "Delete image", "Delete shapes". */
export function deleteLabelOf(pick: Picked): string {
  const kind = pickKind(pick);
  return laterMessage(
    kind === "shape" && pick.objects.length > 1 ? "content.original.delete.shapes" : `content.original.delete.${kind}`,
  );
}

/** The inspector's props for the pick. */
export function originalInspectorProps(
  controller: ContentController,
  pick: Picked,
  options: OriginalInspectorOptions,
): ContentInspectorProps {
  const originals = controller.originals;
  const kind = pickKind(pick);
  const refusal = pick.objects.find((o) => o.readOnly !== undefined)?.readOnly;
  const one = pick.objects.length === 1 ? pick.objects[0] : undefined;
  const box = originals.box(pick);
  const notes = [
    ...(kind === "text" ? [laterMessage("content.original.note.text")] : []),
    ...(kind === "image" ? [laterMessage("content.original.note.shared")] : []),
    laterMessage("content.original.history"),
  ];
  const locked = refusal === undefined ? options.locked : refusalText(refusal);
  const paint = originals.paintOf();
  const vector = vectorProps(controller, pick);
  const points = pointProps(controller, originals.title(pick));
  return {
    title: originals.title(pick),
    context: laterMessage("content.original.context", { page: pick.page + 1 }),
    geometry: {
      ...box,
      keepRatio: options.keepRatio,
      textBox: false,
      fixed: false,
      onChange: (change) => void originals.setBox(change),
      onKeepRatio: (keep) => controller.setKeepRatio(keep),
    },
    arrange: {
      onFront: () => controller.arrangeSelection("front"),
      onForward: () => controller.arrangeSelection("forward"),
      onBackward: () => controller.arrangeSelection("backward"),
      onBack: () => controller.arrangeSelection("back"),
    },
    deleteLabel: deleteLabelOf(pick),
    onDelete: () => controller.deleteSelection(),
    notes,
    ...(kind === "text" && refusal === undefined ? { onEditText: () => controller.editText() } : {}),
    ...(locked === undefined ? {} : { locked }),
    ...(one !== undefined && one.kind === "image" ? pictureProps(controller, one, options) : {}),
    ...(one !== undefined && one.kind === "path" && paint !== undefined
      ? { shape: shapeProps(controller, paint) }
      : {}),
    ...(vector === undefined ? {} : { vector }),
    ...(points === undefined ? {} : { points }),
  };
}
