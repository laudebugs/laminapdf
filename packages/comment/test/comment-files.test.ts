import { describe, expect, it } from "vitest";
import { listenForCommentFiles } from "../src/comment-files.ts";

/** A drag event carrying files of these names. */
function drag(type: string, names: readonly string[], taken = false): Event {
  const event = new Event(type, { cancelable: true });
  Object.defineProperty(event, "dataTransfer", {
    value: { types: names.length === 0 ? ["text/plain"] : ["Files"], files: names.map((name) => ({ name })) },
  });
  if (taken) event.preventDefault();
  return event;
}

/** What `event` did on a listening target: whether the browser's default stopped, and what was taken. */
function fire(event: Event, can = true) {
  const target = new EventTarget();
  let took = 0;
  const stop = listenForCommentFiles(target, () => {
    took += 1;
    return can;
  });
  target.dispatchEvent(event);
  stop();
  return { stopped: event.defaultPrevented, took };
}

describe("comment files dropped on the window", () => {
  it("lets a file drag over, and nothing else", () => {
    expect([fire(drag("dragover", ["a.pdf"])).stopped, fire(drag("dragover", [])).stopped]).toEqual([true, false]);
  });

  it("takes an XFDF or FDF file by its name, whatever its case", () => {
    expect([fire(drag("drop", ["Review.XFDF"])), fire(drag("drop", ["review.fdf", "a.pdf"]))]).toEqual([
      { stopped: true, took: 1 },
      { stopped: true, took: 1 },
    ]);
  });

  it("leaves other files, and a drop something nearer took, alone", () => {
    expect([fire(drag("drop", ["a.pdf", "review.xfdf"])), fire(drag("drop", ["review.xfdf"], true))]).toEqual([
      { stopped: false, took: 0 },
      { stopped: true, took: 0 },
    ]);
  });

  it("leaves the drop to the browser where Import isn't offered", () => {
    expect(fire(drag("drop", ["review.xfdf"]), false)).toEqual({ stopped: false, took: 1 });
  });
});
