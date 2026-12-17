import { ReaderController } from "@laminapdf/ui";
import { fakePlatform } from "@laminapdf/ui/testing";
import { describe, expect, it } from "vitest";
import type { Engine } from "../session.ts";
import { remoteFile } from "./remote-file.ts";
import { watchFragment } from "./watch.ts";

const URL_A = "https://example.com/a.pdf";
const LINKED = `#url=${encodeURIComponent(URL_A)}`;
const URL_B = "https://example.com/b.pdf";
const LINKED_B = `#url=${encodeURIComponent(URL_B)}`;

/** A window whose address changes by `go` (a hashchange) and records every replaceState. */
function fakeWindow(hash: string) {
  let current = hash;
  const replaced: string[] = [];
  const listeners = new Map<string, () => void>();
  const win = {
    location: {
      pathname: "/",
      search: "",
      get hash() {
        return current;
      },
    },
    history: {
      state: null,
      replaceState(_state: unknown, _title: string, url: string) {
        current = url.replace(/^[^#]*/, "");
        replaced.push(url);
      },
    },
    addEventListener: (type: string, listener: () => void) => listeners.set(type, listener),
    removeEventListener: (type: string) => listeners.delete(type),
  };
  const go = (next: string) => {
    current = next;
    listeners.get("hashchange")?.();
  };
  return { win: win as unknown as Window, replaced, go, hash: () => current };
}

/** An engine over `reader`, with what the watcher asks of it: no viewer, no link problem. */
function fakeEngine(reader: ReaderController, problems: string[] = []): Engine {
  const engine = {
    reader,
    getState: () => ({ viewer: undefined, linkProblem: undefined }),
    subscribe: () => () => undefined,
    openRemote: (url: string) => reader.open(remoteFile(url)),
    goTo: () => undefined,
    showLinkProblem: async (problem: string) => {
      if (!(await reader.requestClose())) return false;
      problems.push(problem);
      return true;
    },
  };
  return engine as unknown as Engine;
}

/** A reader holding the linked file, whose close guard answers `leave`. */
async function holding(leave: boolean): Promise<ReaderController> {
  const reader = new ReaderController(fakePlatform(), async () => ({ pageCount: 1 }));
  await reader.open(remoteFile(URL_A));
  reader.setCloseGuard(async () => leave);
  return reader;
}

const settled = () => new Promise((resolve) => setTimeout(resolve, 0));

describe("watchFragment and the close guard", () => {
  it("keeps the document and puts the link back when the guard says no to the address losing #url=", async () => {
    const reader = await holding(false);
    const { win, go, hash } = fakeWindow(LINKED);
    const stop = watchFragment(win, fakeEngine(reader));
    go("");
    await settled();
    expect(reader.getState().phase).toBe("open");
    expect(hash()).toBe(LINKED);
    stop();
  });

  it("closes when the guard lets the document go, and leaves the address without the link", async () => {
    const reader = await holding(true);
    const { win, go, hash } = fakeWindow(LINKED);
    const stop = watchFragment(win, fakeEngine(reader));
    go("");
    await settled();
    expect(reader.getState().phase).toBe("empty");
    expect(hash()).toBe("");
    stop();
  });

  it("shows no link problem and names the open file again when the guard keeps it from an unusable link", async () => {
    const reader = await holding(false);
    const problems: string[] = [];
    const { win, go, hash } = fakeWindow(LINKED);
    const stop = watchFragment(win, fakeEngine(reader, problems));
    go("#url=ftp%3A%2F%2Fexample.com%2Fb.pdf");
    await settled();
    expect(problems).toEqual([]);
    expect(reader.getState().phase).toBe("open");
    expect(hash()).toBe(LINKED);
    stop();
  });

  it("shows the unusable link's problem once the guard lets the document go", async () => {
    const reader = await holding(true);
    const problems: string[] = [];
    const { win, go } = fakeWindow(LINKED);
    const stop = watchFragment(win, fakeEngine(reader, problems));
    go("#url=ftp%3A%2F%2Fexample.com%2Fb.pdf");
    await settled();
    expect(problems).toHaveLength(1);
    expect(reader.getState().phase).toBe("empty");
    stop();
  });
});

describe("watchFragment opening another link", () => {
  it("keeps the document and names it again in the address when the guard says no to the new link", async () => {
    const reader = await holding(false);
    const { win, go, hash } = fakeWindow(LINKED);
    const stop = watchFragment(win, fakeEngine(reader));
    go(LINKED_B);
    await settled();
    expect(reader.getState().phase).toBe("open");
    expect(hash()).toBe(LINKED);
    // The same link again is a change of the address, so it asks again.
    go(LINKED_B);
    await settled();
    expect(hash()).toBe(LINKED);
    stop();
  });

  it("drops the place the refused link asked for", async () => {
    const reader = await holding(false);
    const { win, go, hash } = fakeWindow(LINKED);
    const stop = watchFragment(win, fakeEngine(reader));
    go(`${LINKED_B}&page=40`);
    await settled();
    expect(hash()).toBe(LINKED);
    stop();
  });

  it("names the document again after a change of state while the guard asked took the new link out", async () => {
    const reader = await holding(false);
    // While the dialog shows, the reader's state changes (a rename after Save), and the watcher's
    // listener runs with the address naming a link the reader doesn't hold.
    reader.setCloseGuard(async () => {
      reader.fileRenamed();
      await settled();
      return false;
    });
    const { win, go, hash } = fakeWindow(LINKED);
    const stop = watchFragment(win, fakeEngine(reader));
    go(LINKED_B);
    await settled();
    await settled();
    expect(hash()).toBe(LINKED);
    stop();
  });

  it("lets a second change while the dialog shows stand when the first is answered for it", async () => {
    const reader = await holding(false);
    // As the reader's guard does: a second ask while the dialog shows answers the first "stay".
    let answer: ((leave: boolean) => void) | undefined;
    reader.setCloseGuard(
      () =>
        new Promise<boolean>((resolve) => {
          answer?.(false);
          answer = resolve;
        }),
    );
    const { win, go, hash } = fakeWindow(LINKED);
    const stop = watchFragment(win, fakeEngine(reader));
    go(LINKED_B);
    go(`${LINKED_B}&page=2`);
    await settled();
    expect(hash()).toBe(`${LINKED_B}&page=2`);
    answer?.(true);
    await settled();
    expect(hash()).toBe(`${LINKED_B}&page=2`);
    stop();
  });

  it("opens the new link and keeps it in the address when the guard lets the document go", async () => {
    const reader = await holding(true);
    const { win, go, hash } = fakeWindow(LINKED);
    const stop = watchFragment(win, fakeEngine(reader));
    go(LINKED_B);
    await settled();
    expect(hash()).toBe(LINKED_B);
    stop();
  });

  it("removes the link when the guard keeps a local file", async () => {
    const reader = new ReaderController(fakePlatform(), async () => ({ pageCount: 1 }));
    await reader.open({ name: "local.pdf", size: 0, writable: false, read: async () => new Uint8Array() });
    reader.setCloseGuard(async () => false);
    const { win, go, hash } = fakeWindow("");
    const stop = watchFragment(win, fakeEngine(reader));
    go(LINKED_B);
    await settled();
    expect(reader.getState().phase).toBe("open");
    expect(hash()).toBe("");
    stop();
  });
});
