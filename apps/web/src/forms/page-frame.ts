// A page as the ops take a place on it: its ID and the map from page space (points from the shown
// page's top-left, ADR 0027) to the page's user space. Fill & Sign's placements and Form design's
// fields use it.

import { type PageFrame, pageToUser } from "@laminapdf/viewer";
import type { Engine } from "../session.ts";

/** Page `index` for an op: its ID, its frame and its turn, or undefined when it isn't there. */
export async function pageFrame(
  engine: Engine,
  index: number,
): Promise<
  | {
      readonly id: string;
      readonly frame: PageFrame;
      readonly rotation: number;
      readonly toUser: (point: readonly [number, number]) => { readonly x: number; readonly y: number };
    }
  | undefined
> {
  const info = engine.getState().pages[index];
  if (info === undefined) return undefined;
  const boxes = await engine.pageBoxes(index);
  const frame: PageFrame = { crop: boxes.crop, rotate: info.rotation, unit: boxes.userUnit };
  return { id: info.id, frame, rotation: frame.rotate, toUser: (point) => pageToUser(frame, [point[0], point[1]]) };
}
