import axe from "axe-core";
import { useState } from "react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { userEvent } from "vitest/browser";
import newsreaderUrl from "../../../fonts/files/newsreader-latin-wght-normal.woff2?url";
import type { CommandId } from "../../src/commands/types.ts";
import {
  DEFAULT_APPEARANCE,
  DebugMenu,
  Inspector,
  LeftRail,
  type MenuEntry,
  OpenDropZone,
  OpenFailure,
  PasswordDialog,
  PlatformProvider,
  ReaderController,
  ReaderShell,
  ReaderTopBar,
  type ReaderTopBarProps,
  RepairDetails,
  ShellLayout,
  useGatedEntries,
  ViewSettingsButton,
  WholeFileDownload,
} from "../../src/index.ts";
import { WithCommands } from "../commands.tsx";
import { FakeViewer, fakeFile, fakePlatform } from "../fakes.ts";
import { cleanup, focused, renderIn, settled } from "./render.tsx";

afterEach(cleanup);

const frame = () => new Promise((resolve) => requestAnimationFrame(resolve));
const MORE: MenuEntry<"open" | "rotate">[] = [
  { id: "open", label: "Open another file…", icon: "file" as const },
  { id: "rotate", label: "Rotate clockwise", icon: "rotate-right" },
];

/** A controller that opened `report.pdf` (24 pages), or is still on its way there. */
async function openedController(phase: "open" | "opening" | "needs-password" = "open") {
  const never = new Promise<{ pageCount: number }>(() => undefined);
  const opener = () => {
    if (phase === "opening") return never;
    if (phase === "needs-password") return Promise.reject(Object.assign(new Error(), { code: "password-required" }));
    return Promise.resolve({ pageCount: 24 });
  };
  const controller = new ReaderController(fakePlatform(), opener);
  const done = controller.open(fakeFile("Q3-board-report.pdf"));
  if (phase !== "opening") await done;
  return controller;
}

/** The top bar under the reader's commands, with `actions` as the shell's handlers. */
function TopBar({
  actions,
  ...props
}: Partial<ReaderTopBarProps<"open" | "rotate">> & {
  reader: ReaderController;
  actions?: Partial<Record<CommandId, (args: unknown) => void>>;
}) {
  return (
    <WithCommands
      reader={props.reader}
      {...(props.viewer === undefined ? {} : { viewer: props.viewer })}
      {...(actions === undefined ? {} : { actions })}
    >
      <ReaderTopBar keys="other" more={{ items: MORE, onAction: () => {} }} {...props} />
    </WithCommands>
  );
}

const input = () => document.querySelector(".paper-page-input-field") as HTMLInputElement;
const button = (name: string) =>
  [...document.querySelectorAll("button")].find((b) => b.getAttribute("aria-label") === name || b.textContent === name);
/** The open menu's item whose label starts with `label` (its shortcut chip follows the label). */
const menuItem = (label: string) =>
  [...document.querySelectorAll<HTMLElement>("[role=menuitem]")].find((item) => item.textContent?.startsWith(label));

/** Opens the menu of the button named `trigger` and chooses its item `label`, then waits for it to close. */
async function chooseFrom(trigger: string, label: string): Promise<void> {
  await userEvent.click(button(trigger) as HTMLButtonElement);
  await expect.poll(() => menuItem(label)).toBeDefined();
  await userEvent.click(menuItem(label) as HTMLElement);
  await expect.poll(() => document.querySelector(".paper-popover")).toBeNull();
}

describe("ReaderTopBar", () => {
  it("shows the file name, and Loading pages or Locked only while they apply", async () => {
    const host = renderIn(<TopBar reader={await openedController("opening")} />);
    expect(host.querySelector(".paper-top-bar-name")?.textContent).toBe("Q3-board-report.pdf");
    expect(host.querySelector(".paper-top-bar-note")?.textContent).toBe("Loading pages…");
    cleanup();
    const locked = renderIn(<TopBar reader={await openedController("needs-password")} />);
    expect(locked.querySelector(".paper-top-bar-note")?.textContent).toBe("Locked");
    cleanup();
    const open = renderIn(<TopBar reader={await openedController()} viewer={new FakeViewer()} />);
    expect(open.querySelector(".paper-top-bar-note")).toBeNull();
  });

  it("keeps a disabled page field, still announced, while the document is locked", async () => {
    const host = renderIn(<TopBar reader={await openedController("needs-password")} viewer={new FakeViewer()} />);
    expect(input().getAttribute("aria-disabled")).toBe("true");
    expect(host.querySelector(".paper-page-input-total")?.textContent).toBe("/ –");
    expect(host.querySelector(".paper-zoom-percent")).toBeNull();
    expect(button("Sidebar")).toBeUndefined();
  });

  it("shows the shell's home content, and no document controls, without a document", () => {
    const controller = new ReaderController(fakePlatform(), async () => ({ pageCount: 1 }));
    const host = renderIn(<TopBar reader={controller} home={<span>lamina</span>} viewer={new FakeViewer()} />);
    expect(host.querySelector(".paper-top-bar-file")?.textContent).toBe("lamina");
    expect(host.querySelector(".paper-page-input")).toBeNull();
  });

  it("toggles the sidebar with aria-pressed, by running view.toggle-sidebar", async () => {
    const toggleSidebar = vi.fn();
    const reader = await openedController();
    renderIn(<TopBar reader={reader} sidebarOpen actions={{ "view.toggle-sidebar": toggleSidebar }} />);
    const toggle = button("Sidebar") as HTMLButtonElement;
    expect(toggle.getAttribute("aria-pressed")).toBe("true");
    await userEvent.click(toggle);
    expect(toggleSidebar).toHaveBeenCalledOnce();
  });

  it("leaves the sidebar toggle and Commands out until the shell handles them", async () => {
    const host = renderIn(<TopBar reader={await openedController()} />);
    expect(button("Sidebar")).toBeUndefined();
    expect(host.querySelector(".paper-commands-button")).toBeNull();
  });

  it("shows Commands with palette.open's shortcut, and runs it", async () => {
    const openPalette = vi.fn();
    const host = renderIn(<TopBar reader={await openedController()} actions={{ "palette.open": openPalette }} />);
    const commands = host.querySelector(".paper-commands-button") as HTMLButtonElement;
    expect(commands.textContent).toBe("CommandsCtrl K");
    await userEvent.click(commands);
    expect(openPalette).toHaveBeenCalledOnce();
  });

  it("puts an × named for the file after its name, which runs file.close, while the shell handles it (R19)", async () => {
    const close = vi.fn();
    const host = renderIn(<TopBar reader={await openedController()} actions={{ "file.close": close }} />);
    const x = button("Close Q3-board-report.pdf") as HTMLButtonElement;
    // Right after the name, so the name and its × read as one, like a tab.
    expect(host.querySelector(".paper-top-bar-name")?.nextElementSibling).toBe(x);
    await userEvent.hover(x);
    await expect.poll(() => document.querySelector('[role="tooltip"]')?.textContent).toBe("Close document");
    await userEvent.click(x);
    expect(close).toHaveBeenCalledOnce();
  });

  it("keeps the whole of the name's last letter and leaves 8 px before the × (R19)", async () => {
    // The name in its own typeface: Newsreader's "f" reaches 2.6 px past its advance at 16 px.
    const face = new FontFace("Newsreader", `url(${newsreaderUrl})`, { weight: "200 800" });
    document.fonts.add(await face.load());
    const reader = new ReaderController(fakePlatform(), async () => ({ pageCount: 3 }));
    await reader.open(fakeFile("brief.pdf"));
    const host = renderIn(<TopBar reader={reader} actions={{ "file.close": () => {} }} />);
    const name = host.querySelector(".paper-top-bar-name") as HTMLElement;
    const style = getComputedStyle(name);
    const ink = document.createElement("canvas").getContext("2d") as CanvasRenderingContext2D;
    ink.font = `${style.fontWeight} ${style.fontSize} ${style.fontFamily}`;
    const box = name.getBoundingClientRect();
    const inkEnd =
      box.left + Number.parseFloat(style.paddingInlineStart) + ink.measureText("brief.pdf").actualBoundingBoxRight;
    const textEnd = box.right - Number.parseFloat(style.paddingInlineEnd);
    const x = (button("Close brief.pdf") as HTMLElement).getBoundingClientRect();
    expect({ inkInside: inkEnd <= box.right + 0.5, gap: Math.round(x.left - textEnd) }).toEqual({
      inkInside: true,
      gap: 8,
    });
  });

  it("never cuts a long name below about ten characters: a narrower bar wraps its tools instead", async () => {
    const reader = new ReaderController(fakePlatform(), async () => ({ pageCount: 3 }));
    await reader.open(fakeFile("Quarterly housing trust board report - final draft.pdf"));
    const host = renderIn(<TopBar reader={reader} viewer={new FakeViewer()} actions={{ "file.close": () => {} }} />);
    const name = host.querySelector(".paper-top-bar-name") as HTMLElement;
    const floor = Number.parseFloat(getComputedStyle(name).minInlineSize);
    const narrowest: number[] = [];
    for (let width = 1400; width >= 500; width -= 25) {
      host.style.inlineSize = `${width}px`;
      narrowest.push(Math.floor(name.getBoundingClientRect().width));
    }
    expect({ floor, narrowest: Math.min(...narrowest) >= floor }).toEqual({ floor: 96, narrowest: true });
  });

  it("shows the × while a document opens or asks for a password, never without one or without a handler", async () => {
    const actions = { "file.close": () => {} };
    renderIn(<TopBar reader={await openedController("opening")} actions={actions} />);
    expect(button("Close Q3-board-report.pdf")).toBeDefined();
    cleanup();
    renderIn(<TopBar reader={await openedController("needs-password")} actions={actions} />);
    expect(button("Close Q3-board-report.pdf")).toBeDefined();
    cleanup();
    const empty = new ReaderController(fakePlatform(), async () => ({ pageCount: 1 }));
    const home = renderIn(<TopBar reader={empty} actions={actions} />);
    expect(home.querySelector('[aria-label^="Close"]')).toBeNull();
    cleanup();
    // The desktop app gives no handler: its tabs close documents.
    renderIn(<TopBar reader={await openedController()} />);
    expect(button("Close Q3-board-report.pdf")).toBeUndefined();
  });

  it("runs More's items, which open from the keyboard", async () => {
    const onAction = vi.fn();
    renderIn(<TopBar reader={await openedController()} more={{ items: MORE, onAction }} />);
    (button("More") as HTMLButtonElement).focus();
    await userEvent.keyboard("{Enter}");
    await frame();
    await userEvent.keyboard("{ArrowDown}{Enter}");
    expect(onAction).toHaveBeenCalledWith("rotate");
  });

  it("passes axe", async () => {
    const host = renderIn(
      <TopBar
        reader={await openedController()}
        viewer={new FakeViewer()}
        sidebarOpen={false}
        actions={{ "view.toggle-sidebar": () => {}, "palette.open": () => {}, "file.close": () => {} }}
      />,
    );
    await settled();
    const { violations } = await axe.run(host, { resultTypes: ["violations"] });
    expect(violations.map((v) => v.id)).toEqual([]);
  });
});

describe("PageInput", () => {
  it("shows the current page and the count, and follows the viewer", async () => {
    const viewer = new FakeViewer({ currentPage: 2 });
    const host = renderIn(<TopBar reader={await openedController()} viewer={viewer} />);
    expect(input().value).toBe("3");
    expect(host.querySelector(".paper-page-input-total")?.textContent).toBe("/ 24");
    viewer.set({ currentPage: 6 });
    await frame();
    expect(input().value).toBe("7");
  });

  it("goes to a typed page on Enter", async () => {
    const viewer = new FakeViewer();
    renderIn(<TopBar reader={await openedController()} viewer={viewer} />);
    await userEvent.click(input());
    await userEvent.keyboard("12{Enter}");
    expect(viewer.calls).toEqual([{ method: "jumpToPage", value: 11 }]);
  });

  it("announces a page that doesn't exist, and goes back to the current one", async () => {
    const viewer = new FakeViewer();
    renderIn(<TopBar reader={await openedController()} viewer={viewer} />);
    await userEvent.click(input());
    await userEvent.keyboard("99{Enter}");
    expect(viewer.calls).toEqual([]);
    expect(input().value).toBe("3");
    expect(input().getAttribute("aria-invalid")).toBe("true");
    const status = document.getElementById(input().getAttribute("aria-describedby") ?? "");
    expect(status?.getAttribute("role")).toBe("status");
    expect(status?.textContent).toBe("There is no page 99. Enter a page from 1 to 24.");
  });

  it("puts the current page back on Escape, without closing anything around it", async () => {
    const onKeyDown = vi.fn();
    renderIn(
      // biome-ignore lint/a11y/noStaticElementInteractions: listens for an Escape that should never reach it
      <div onKeyDown={(e) => e.key === "Escape" && onKeyDown()}>
        <TopBar reader={await openedController()} viewer={new FakeViewer()} />
      </div>,
    );
    await userEvent.click(input());
    await userEvent.keyboard("5{Escape}");
    expect(input().value).toBe("3");
    expect(onKeyDown).not.toHaveBeenCalled();
  });

  it("puts the current page back, announcing nothing, when the field is emptied", async () => {
    const viewer = new FakeViewer();
    renderIn(<TopBar reader={await openedController()} viewer={viewer} />);
    await userEvent.click(input());
    await userEvent.keyboard("{Backspace}{Enter}");
    expect(input().value).toBe("3");
    expect(input().getAttribute("aria-invalid")).toBeNull();
    expect(viewer.calls).toEqual([]);
  });

  it("announces the same mistake twice, and drops it on leaving the field", async () => {
    renderIn(<TopBar reader={await openedController()} viewer={new FakeViewer()} />);
    await userEvent.click(input());
    await userEvent.keyboard("99{Enter}");
    const first = document.querySelector("[role=status] > span");
    await userEvent.keyboard("99{Enter}");
    const second = document.querySelector("[role=status] > span");
    expect(second?.textContent).toBe(first?.textContent);
    expect(second).not.toBe(first);
    await userEvent.tab();
    expect(input().getAttribute("aria-invalid")).toBeNull();
  });

  it("shows a page label with its position, and goes to a typed label", async () => {
    const labels = [...Array.from({ length: 21 }, (_, n) => String(n + 1)), "A-1", "A-2", "A-3"];
    const viewer = new FakeViewer({ currentPage: 21 });
    const host = renderIn(<TopBar reader={await openedController()} viewer={viewer} labels={labels} />);
    expect(input().value).toBe("A-1");
    expect(host.querySelector(".paper-page-input-total")?.textContent).toBe("(22 / 24)");
    await userEvent.click(input());
    await userEvent.keyboard("a-3{Enter}");
    expect(viewer.calls).toEqual([{ method: "jumpToPage", value: 23 }]);
  });
});

/** View settings as the apps give it: a popover whose open state `view.settings` sets. */
function BarWithView({ reader }: { reader: ReaderController }) {
  const [open, setOpen] = useState(false);
  const view = (
    <ViewSettingsButton
      appearance={DEFAULT_APPEARANCE}
      onChange={() => {}}
      isOpen={open}
      onOpenChange={setOpen}
      onMoreSettings={() => {}}
    />
  );
  return (
    <TopBar reader={reader} viewer={new FakeViewer()} view={view} actions={{ "view.settings": () => setOpen(true) }} />
  );
}

describe("ReaderTopBar's More menu", () => {
  /** The labels of the open menu's items, without their shortcut chips. */
  const labels = () =>
    [...document.querySelectorAll<HTMLElement>("[role=menuitem] .paper-menu-label")].map((label) => label.textContent);

  it("starts with View settings and Reader mode, before the app's items, and runs their commands", async () => {
    const run = vi.fn();
    renderIn(
      <TopBar
        reader={await openedController()}
        viewer={new FakeViewer()}
        view={<span />}
        actions={{ "view.settings": () => run("view.settings"), "view.reader-mode": () => run("view.reader-mode") }}
      />,
    );
    await userEvent.click(button("More") as HTMLButtonElement);
    await expect.poll(labels).toEqual(["View settings", "Reader mode", "Open another file…", "Rotate clockwise"]);
    await userEvent.click(menuItem("Reader mode") as HTMLElement);
    expect(run).toHaveBeenCalledWith("view.reader-mode");
  });

  it("offers Reader settings and Leave reader mode while reader mode is on, named by the panel's state", async () => {
    const reader = await openedController();
    const actions = { "view.reader-settings": () => {}, "view.reader-mode": () => {} };
    renderIn(<TopBar reader={reader} viewer={new FakeViewer()} view={<span />} readerMode actions={actions} />);
    await userEvent.click(button("More") as HTMLButtonElement);
    await expect
      .poll(labels)
      .toEqual(["Reader settings", "Leave reader mode", "Open another file…", "Rotate clockwise"]);
    cleanup();
    renderIn(
      <TopBar
        reader={reader}
        viewer={new FakeViewer()}
        view={<span />}
        readerMode
        readerSettingsOpen
        actions={actions}
      />,
    );
    await userEvent.click(button("More") as HTMLButtonElement);
    await expect.poll(() => labels()[0]).toBe("Close reader settings");
  });

  it("offers View settings without a document, and no Reader mode", async () => {
    const reader = new ReaderController(fakePlatform(), async () => ({ pageCount: 1 }));
    renderIn(
      <TopBar reader={reader} view={<span />} actions={{ "view.settings": () => {}, "view.reader-mode": () => {} }} />,
    );
    await userEvent.click(button("More") as HTMLButtonElement);
    await expect.poll(labels).toEqual(["View settings", "Open another file…", "Rotate clockwise"]);
  });

  it("opens View settings against More, and gives the focus back to More when it closes", async () => {
    renderIn(<BarWithView reader={await openedController()} />);
    (button("More") as HTMLButtonElement).focus();
    await userEvent.keyboard("{Enter}");
    await expect.poll(() => focused().textContent).toContain("View settings");
    await userEvent.keyboard("{Enter}");
    await expect.poll(() => document.querySelector("[role=dialog][aria-label=View]")).not.toBeNull();
    await userEvent.keyboard("{Escape}");
    await expect.poll(() => document.querySelector("[role=dialog][aria-label=View]")).toBeNull();
    await expect.poll(() => focused().getAttribute("aria-label")).toBe("More");
  });
});

describe("ZoomControl", () => {
  it("shows the zoom, and zooms in and out from its menu", async () => {
    const viewer = new FakeViewer({ percent: 110 });
    renderIn(<TopBar reader={await openedController()} viewer={viewer} />);
    expect(button("Zoom, 110%")?.textContent).toBe("110%");
    await chooseFrom("Zoom, 110%", "Zoom in");
    await chooseFrom("Zoom, 110%", "Zoom out");
    expect(viewer.calls).toEqual([
      { method: "setZoom", value: 125 },
      { method: "setZoom", value: 100 },
    ]);
  });

  it("sets a fit mode or a preset from its menu, by keyboard", async () => {
    const viewer = new FakeViewer();
    renderIn(<TopBar reader={await openedController()} viewer={viewer} />);
    (button("Zoom, 110%") as HTMLButtonElement).focus();
    await userEvent.keyboard("{Enter}");
    await frame();
    expect(focused().textContent).toContain("Zoom in");
    await userEvent.keyboard("{ArrowDown}{ArrowDown}");
    expect(focused().textContent).toBe("Fit width");
    await userEvent.keyboard("{Enter}");
    // Reopened once the first menu has left: reopening during its 80 ms exit loses focus to the
    // page (React Aria restores the old menu's focus as it unmounts; issue linked in the PR).
    await expect.poll(() => document.querySelector(".paper-popover")).toBeNull();
    (button("Zoom, 110%") as HTMLButtonElement).focus();
    await userEvent.keyboard("{Enter}");
    await expect.poll(() => focused().closest("[role=menu]")).not.toBeNull();
    await userEvent.keyboard("{End}{Enter}");
    expect(viewer.calls).toEqual([
      { method: "setZoom", value: "fit-width" },
      { method: "setZoom", value: 400 },
    ]);
  });

  it("can't zoom past the viewer's range", async () => {
    const viewer = new FakeViewer({ percent: 800 });
    renderIn(<TopBar reader={await openedController()} viewer={viewer} />);
    await userEvent.click(button("Zoom, 800%") as HTMLButtonElement);
    await expect.poll(() => menuItem("Zoom in")?.getAttribute("aria-disabled")).toBe("true");
    expect(menuItem("Zoom out")?.getAttribute("aria-disabled")).toBeNull();
  });
});

/** A More menu whose Save item needs the save dialog. */
function GatedMore({ onItems }: { onItems: (items: MenuEntry<"open" | "save">[]) => void }) {
  onItems(
    useGatedEntries<"open" | "save">([
      { id: "open", label: "Open another file…", icon: "file" as const },
      { id: "save", label: "Save a copy…", icon: "file" as const, needs: "canSaveAsDialog" },
    ]),
  );
  return null;
}

describe("useGatedEntries", () => {
  const itemsFor = (platform: ReturnType<typeof fakePlatform>) => {
    let seen: MenuEntry<"open" | "save">[] = [];
    renderIn(
      <PlatformProvider platform={platform}>
        <GatedMore
          onItems={(items) => {
            seen = items;
          }}
        />
      </PlatformProvider>,
    );
    return seen;
  };

  it("keeps an item the platform can do, disables one it could, and leaves out one it never can", () => {
    expect(itemsFor(fakePlatform({ flags: { canSaveAsDialog: true } })).at(-1)).toEqual({
      id: "save",
      label: "Save a copy…",
      icon: "file",
    });
    const reason = "Use a browser that can save to your files.";
    expect(itemsFor(fakePlatform({ reasons: { canSaveAsDialog: reason } })).at(-1)).toMatchObject({
      isDisabled: true,
      disabledReason: reason,
    });
    expect(itemsFor(fakePlatform()).map((item) => item.id)).toEqual(["open"]);
  });
});

describe("ReaderShell", () => {
  it("lays out the slots with the page's landmarks, the canvas taking the space left", async () => {
    const layout = new ShellLayout();
    layout.toggleRail();
    layout.openInspector({ id: "repairs", selection: false });
    const host = renderIn(
      <div style={{ blockSize: "600px" }}>
        <ReaderShell
          layout={layout}
          topBar={<TopBar reader={await openedController()} />}
          rail={<LeftRail layout={layout} tabs={[{ id: "pages", label: "Pages", panel: "Pages" }]} />}
          inspector={
            <Inspector layout={layout} label="Repair details">
              Details
            </Inspector>
          }
          status={<span>0 network requests for this document</span>}
        >
          <div data-testid="viewer" />
        </ReaderShell>
      </div>,
    );
    // Wait out the inspector's slide, where motion is allowed: its box is placed only once it ends.
    await settled();
    expect(host.querySelector("header")?.className).toBe("paper-top-bar");
    expect(host.querySelector("main [data-testid=viewer]")).not.toBeNull();
    expect(host.querySelector("footer")?.textContent).toBe("0 network requests for this document");
    const canvas = (host.querySelector("main") as HTMLElement).getBoundingClientRect();
    const rail = (host.querySelector("nav.paper-left-rail") as HTMLElement).getBoundingClientRect();
    const inspector = (host.querySelector("aside.paper-inspector") as HTMLElement).getBoundingClientRect();
    expect(rail.width).toBeCloseTo(220, 0);
    expect(inspector.width).toBeCloseTo(288, 0);
    expect(canvas.left).toBeCloseTo(rail.right, 0);
    expect(canvas.right).toBeCloseTo(inspector.left, 0);
    expect(canvas.height).toBeGreaterThan(400);
  });
});

/** A reader whose document needs a password: `answers` are the opener's replies to each try. */
function lockedReader(...answers: ("wrong" | "open" | "wait")[]) {
  const tried: (string | undefined)[] = [];
  const opener = (_file: unknown, password: string | undefined) => {
    tried.push(password);
    if (password === undefined) return Promise.reject(Object.assign(new Error(), { code: "password-required" }));
    const answer = answers.shift();
    if (answer === "wait") return new Promise<{ pageCount: number }>(() => undefined);
    if (answer === "wrong") return Promise.reject(Object.assign(new Error(), { code: "wrong-password" }));
    return Promise.resolve({ pageCount: 24 });
  };
  return { reader: new ReaderController(fakePlatform(), opener), tried };
}

const passwordField = () => document.querySelector(".paper-password-input") as HTMLInputElement;

describe("PasswordDialog", () => {
  it("asks for the password when the document needs one, focused on the field", async () => {
    const { reader } = lockedReader();
    renderIn(<PasswordDialog reader={reader} />);
    // Polled: an overlay plays its exit before it leaves the page.
    await expect.poll(() => document.querySelector("[role=dialog]")).toBeNull();
    await reader.open(fakeFile("Q3-board-report.pdf"));
    await frame();
    const dialog = document.querySelector("[role=dialog]") as HTMLElement;
    expect(dialog.getAttribute("aria-labelledby")).not.toBeNull();
    expect(dialog.textContent).toContain("Q3-board-report.pdf is encrypted.");
    expect(focused()).toBe(passwordField());
    expect(passwordField().type).toBe("password");
    // A PDF's password isn't a sign-in: browsers and password managers are asked to leave it alone.
    expect(passwordField().getAttribute("autocomplete")).toBe("off");
    expect(passwordField().getAttribute("data-lpignore")).toBe("true");
  });

  it("sends the password on Enter, shows Opening while it is tried, and closes once open", async () => {
    const { reader, tried } = lockedReader("open");
    renderIn(<PasswordDialog reader={reader} />);
    await reader.open(fakeFile());
    await frame();
    await userEvent.keyboard("hunter2{Enter}");
    await frame();
    expect(tried).toEqual([undefined, "hunter2"]);
    await expect.poll(() => document.querySelector("[role=dialog]")).toBeNull();
    expect(reader.getState().phase).toBe("open");
  });

  it("keeps Open focused and pending as Opening while a try runs", async () => {
    const { reader, tried } = lockedReader("wait");
    renderIn(<PasswordDialog reader={reader} />);
    await reader.open(fakeFile());
    await frame();
    await userEvent.keyboard("hunter2");
    await userEvent.click(button("Open") as HTMLButtonElement);
    await frame();
    const open = button("Opening…") as HTMLButtonElement;
    expect(focused()).toBe(open);
    expect(open.getAttribute("aria-disabled")).toBe("true");
    await userEvent.keyboard("{Enter}");
    expect(tried).toEqual([undefined, "hunter2"]);
  });

  it("puts focus back in the field, text selected, when a clicked Open finds the password wrong", async () => {
    const { reader } = lockedReader("wrong");
    renderIn(<PasswordDialog reader={reader} />);
    await reader.open(fakeFile());
    await frame();
    await userEvent.keyboard("hunter3");
    await userEvent.click(button("Open") as HTMLButtonElement);
    await expect.poll(() => focused()).toBe(passwordField());
    expect([passwordField().selectionStart, passwordField().selectionEnd]).toEqual([0, 7]);
  });

  it("stays open on a click outside it, since the question needs an answer", async () => {
    const { reader } = lockedReader();
    renderIn(<PasswordDialog reader={reader} />);
    await reader.open(fakeFile());
    await frame();
    await userEvent.click(document.body, { position: { x: 5, y: 5 } });
    await frame();
    expect(document.querySelector("[role=dialog]")).not.toBeNull();
    expect(reader.getState().phase).toBe("needs-password");
  });

  it("forgets what was typed when another document opens during a try", async () => {
    const { reader } = lockedReader("wait");
    renderIn(<PasswordDialog reader={reader} />);
    await reader.open(fakeFile("first.pdf"));
    await frame();
    await userEvent.keyboard("first-secret{Enter}");
    await frame();
    await reader.open(fakeFile("second.pdf"));
    await frame();
    expect(document.querySelector("[role=dialog]")?.textContent).toContain("second.pdf is encrypted.");
    expect(passwordField().value).toBe("");
  });

  it("says a password was wrong under the field, which keeps focus with its text selected", async () => {
    const { reader } = lockedReader("wrong");
    renderIn(<PasswordDialog reader={reader} />);
    await reader.open(fakeFile());
    await frame();
    await userEvent.keyboard("hunter3{Enter}");
    await expect.poll(() => document.querySelector("[role=alert]")?.textContent).toContain("didn't open the file");
    const field = passwordField();
    expect(field.getAttribute("aria-invalid")).toBe("true");
    expect(document.getElementById(field.getAttribute("aria-describedby") ?? "")?.getAttribute("role")).toBe("alert");
    expect(focused()).toBe(field);
    expect([field.selectionStart, field.selectionEnd]).toEqual([0, 7]);
  });

  it("shows the password while Show is pressed", async () => {
    const { reader } = lockedReader();
    renderIn(<PasswordDialog reader={reader} />);
    await reader.open(fakeFile());
    await frame();
    const show = button("Show password") as HTMLButtonElement;
    expect(show.textContent).toBe("Show");
    await userEvent.click(show);
    expect(show.getAttribute("aria-pressed")).toBe("true");
    expect(passwordField().type).toBe("text");
  });

  it.each(["Cancel", "Escape"])("goes back to the home screen on %s, forgetting what was typed", async (how) => {
    const { reader } = lockedReader();
    renderIn(<PasswordDialog reader={reader} />);
    await reader.open(fakeFile());
    await frame();
    await userEvent.keyboard("secret");
    if (how === "Cancel") await userEvent.click(button("Cancel") as HTMLButtonElement);
    else await userEvent.keyboard("{Escape}");
    await expect.poll(() => document.querySelector("[role=dialog]")).toBeNull();
    expect(reader.getState().phase).toBe("empty");
    await reader.open(fakeFile());
    await frame();
    expect(passwordField().value).toBe("");
  });

  it("passes axe, wrong password shown", async () => {
    const { reader } = lockedReader("wrong");
    renderIn(<PasswordDialog reader={reader} />);
    await reader.open(fakeFile());
    await frame();
    await userEvent.keyboard("x{Enter}");
    await expect.poll(() => document.querySelector("[role=alert]")).not.toBeNull();
    await settled();
    const { violations } = await axe.run(document.querySelector("[role=dialog]") as HTMLElement, {
      resultTypes: ["violations"],
    });
    expect(violations.map((v) => v.id)).toEqual([]);
  });
});

/** Drags `files` over the window and drops them, as a file manager would. */
function dropFiles(...files: File[]) {
  const data = new DataTransfer();
  for (const file of files) data.items.add(file);
  const target = document.querySelector(".paper-open-zone") as HTMLElement;
  target.dispatchEvent(new DragEvent("dragenter", { bubbles: true, cancelable: true, dataTransfer: data }));
  target.dispatchEvent(new DragEvent("dragover", { bubbles: true, cancelable: true, dataTransfer: data }));
  return () => target.dispatchEvent(new DragEvent("drop", { bubbles: true, cancelable: true, dataTransfer: data }));
}

describe("OpenDropZone", () => {
  const pdf = new File(["%PDF-1.7\n%…"], "Q3-board-report.pdf", { type: "application/pdf" });

  function home(platform = fakePlatform(), focusHeading = false) {
    const opened: string[] = [];
    const reader = new ReaderController(platform, async (file) => {
      opened.push(file.name);
      return { pageCount: 1 };
    });
    renderIn(
      <PlatformProvider platform={platform}>
        <OpenDropZone reader={reader} keys="other" focusHeading={focusHeading}>
          <p>Lamina PDF reads PDFs inside this browser tab.</p>
        </OpenDropZone>
      </PlatformProvider>,
    );
    return { reader, opened, platform };
  }

  it("is a labelled section whose only stop is Choose a file, which asks the platform and opens the PDF", async () => {
    const report = { name: "report.pdf", size: 5, read: async () => new Uint8Array(), writable: false };
    const { platform, opened } = home(fakePlatform({ picked: [report] }));
    const section = document.querySelector("section.paper-open") as HTMLElement;
    expect(section.getAttribute("aria-labelledby")).not.toBeNull();
    await userEvent.tab();
    expect(focused().textContent).toBe("Choose a file");
    await userEvent.keyboard("{Enter}");
    expect(platform.calls.openFiles).toEqual([{ multiple: false }]);
    await expect.poll(() => opened).toEqual(["report.pdf"]);
  });

  it("scrolls when its Recent list runs past a short window, though the canvas clips its overflow", () => {
    const reader = new ReaderController(fakePlatform(), async () => ({ pageCount: 1 }));
    renderIn(
      <PlatformProvider platform={fakePlatform()}>
        <main className="paper-reader-canvas" style={{ blockSize: 400, overflow: "hidden" }}>
          <OpenDropZone reader={reader} keys="other" focusHeading={false}>
            <ul>
              {Array.from({ length: 30 }, (_, n) => `Recent file ${n + 1}.pdf`).map((name) => (
                <li key={name} style={{ blockSize: 40 }}>
                  {name}
                </li>
              ))}
            </ul>
          </OpenDropZone>
        </main>
      </PlatformProvider>,
    );
    const area = document.querySelector<HTMLElement>(".paper-open-scroll");
    if (area === null) throw new Error("no scroll area");
    area.scrollTop = area.scrollHeight;
    const last = [...document.querySelectorAll("li")].at(-1)?.getBoundingClientRect();
    const canvas = document.querySelector(".paper-reader-canvas")?.getBoundingClientRect();
    expect(last && canvas && last.bottom <= canvas.bottom + 1).toBe(true);
  });

  it("moves focus to its heading only when the shell asks, after a close (R19), with Choose a file still the next stop", async () => {
    home();
    expect(document.activeElement).toBe(document.body);
    cleanup();
    home(fakePlatform(), true);
    const heading = document.querySelector(".paper-open-heading");
    await expect.poll(() => document.activeElement).toBe(heading);
    await userEvent.tab();
    expect(focused().textContent).toBe("Choose a file");
  });

  it("covers the window while a file is dragged over it, and opens a dropped PDF", async () => {
    const { opened } = home();
    const drop = dropFiles(pdf);
    // Polled: on a busy runner Firefox can take more than a frame to show the overlay.
    await expect.poll(() => document.querySelector(".paper-open-overlay")?.textContent).toBe("Drop to open the PDF");
    drop();
    await expect.poll(() => opened).toEqual(["Q3-board-report.pdf"]);
    expect(document.querySelector(".paper-open-overlay")).toBeNull();
  });

  it("leaves drops to a shell that takes them itself, and opens nothing", async () => {
    const { opened } = home(fakePlatform({ flags: { shellTakesDrops: true } }));
    const drop = dropFiles(pdf);
    drop();
    // A frame for anything the drop would have started.
    await new Promise((resolve) => requestAnimationFrame(resolve));
    expect([document.querySelector(".paper-open-overlay"), opened]).toEqual([null, []]);
  });

  it("opens a file named .pdf without a header, which the reader may repair", async () => {
    const { opened } = home();
    dropFiles(new File(["damaged bytes"], "Minutes-september.PDF"))();
    await expect.poll(() => opened).toEqual(["Minutes-september.PDF"]);
  });

  it("checks a picked file as it checks a dropped one", async () => {
    const notes = {
      name: "notes.txt",
      size: 5,
      read: async () => new Uint8Array([104, 101, 108, 108, 111]),
      writable: false,
    };
    const { opened } = home(fakePlatform({ picked: [notes] }));
    await userEvent.click(button("Choose a file") as HTMLButtonElement);
    await expect.poll(() => document.querySelector("[role=alert]")?.textContent).toContain("That isn't a PDF.");
    expect(opened).toEqual([]);
  });

  it("says a file couldn't be read, rather than failing silently", async () => {
    const gone = {
      name: "moved.bin",
      size: 5,
      read: () => Promise.reject(new DOMException("gone", "NotFoundError")),
      writable: false,
    };
    home(fakePlatform({ picked: [gone] }));
    await userEvent.click(button("Choose a file") as HTMLButtonElement);
    await expect.poll(() => document.querySelector("[role=alert]")?.textContent).toContain("couldn't be read");
  });

  it("refuses a file that isn't a PDF, with a message, and opens nothing", async () => {
    const { opened } = home();
    dropFiles(new File(["hello"], "notes.pdf.txt", { type: "text/plain" }))();
    await expect
      .poll(() => document.querySelector("[role=alert]")?.textContent)
      .toBe("That isn't a PDF. Lamina PDF opens PDF files only.");
    expect(opened).toEqual([]);
  });

  it("opens a PDF whose header follows a few leading bytes, as many files do", async () => {
    const { opened } = home();
    dropFiles(new File(["﻿junk%PDF-1.4\n"], "scan.pdf"))();
    await expect.poll(() => opened).toEqual(["scan.pdf"]);
  });

  it("passes axe, with the shell's content under it", async () => {
    home();
    await settled();
    const { violations } = await axe.run(document.querySelector("section.paper-open") as HTMLElement, {
      resultTypes: ["violations"],
    });
    expect(violations.map((v) => v.id)).toEqual([]);
  });
});

describe("RepairDetails", () => {
  const repairs = [
    { code: "xref-repaired" },
    { code: "stream-length-recovered", pages: [3, 4, 9] },
    { code: "outline-item-skipped" },
    { code: "content-syntax" },
    { code: "invalid-date" },
    { code: "invalid-box" },
    { code: "a-code-from-the-future" },
  ];

  it("names itself, explains each repair over its code, and shows five kinds until asked for all", async () => {
    const host = renderIn(
      <RepairDetails fileName="Q3-board-report.pdf" repairs={repairs} onClose={() => {}} onCopy={() => {}} />,
    );
    const aside = host.querySelector("aside") as HTMLElement;
    expect(document.getElementById(aside.getAttribute("aria-labelledby") ?? "")?.textContent).toBe("Repaired on open");
    const rows = () => [...host.querySelectorAll(".paper-repair-row")].map((row) => row.textContent);
    expect(rows()).toHaveLength(5);
    expect(rows()[1]).toBe("Measured page data whose stated length was wrongstream-length-recovered · pages 3, 4, 9");
    await userEvent.click(button("Show all 7") as HTMLButtonElement);
    expect(rows()).toHaveLength(7);
    expect(focused().textContent).toBe(rows()[5]);
    expect(rows()[6]).toBe("Repaired a problem in the filea-code-from-the-future");
  });

  it("closes on Escape or its close button, and copies its details", async () => {
    const onClose = vi.fn();
    const onCopy = vi.fn();
    renderIn(
      <RepairDetails
        fileName="Q3-board-report.pdf"
        repairs={repairs}
        notRun={["This file contains JavaScript. Lamina PDF never runs it."]}
        onClose={onClose}
        onCopy={onCopy}
      />,
    );
    await userEvent.click(button("Copy details") as HTMLButtonElement);
    expect(onCopy).toHaveBeenCalledOnce();
    await userEvent.keyboard("{Escape}");
    await userEvent.click(button("Close repair details") as HTMLButtonElement);
    expect(onClose).toHaveBeenCalledTimes(2);
  });

  it("passes axe", async () => {
    const host = renderIn(
      <RepairDetails
        fileName="Q3-board-report.pdf"
        repairs={repairs}
        notRun={["This file contains JavaScript. Lamina PDF never runs it."]}
        onClose={() => {}}
        onCopy={() => {}}
      />,
    );
    await settled();
    const { violations } = await axe.run(host, { resultTypes: ["violations"] });
    expect(violations.map((v) => v.id)).toEqual([]);
  });
});

describe("OpenFailure", () => {
  it("is announced, says why in words, and focuses Try another file", async () => {
    const onTryAnother = vi.fn();
    const host = renderIn(
      <OpenFailure
        error={{ code: "missing-root", message: "no /Root" }}
        detail="1.8 MB read"
        onTryAnother={onTryAnother}
        onCopy={() => {}}
      />,
    );
    await frame();
    const page = host.querySelector("[role=alert]") as HTMLElement;
    expect(page.querySelector("h2")?.textContent).toBe("This file can't be opened");
    expect(page.textContent).toContain("couldn't find the document's list of pages");
    expect(page.querySelector(".paper-failure-code")?.textContent).toBe("missing-root · 1.8 MB read");
    expect(focused().textContent).toBe("Try another file");
    await userEvent.keyboard("{Enter}");
    expect(onTryAnother).toHaveBeenCalledOnce();
  });

  it("passes axe", async () => {
    const host = renderIn(
      <OpenFailure error={{ code: "not-pdf", message: "" }} onTryAnother={() => {}} onCopy={() => {}} />,
    );
    await settled();
    const { violations } = await axe.run(host, { resultTypes: ["violations"] });
    expect(violations.map((v) => v.id)).toEqual([]);
  });
});

describe("WholeFileDownload", () => {
  it("shows megabytes and the percentage, and cancels", async () => {
    const onCancel = vi.fn();
    const host = renderIn(
      <div style={{ position: "relative", blockSize: "400px" }}>
        <WholeFileDownload loaded={29.8 * 1024 * 1024} total={48 * 1024 * 1024} onCancel={onCancel} />
      </div>,
    );
    const bar = host.querySelector("[role=progressbar]") as HTMLElement;
    expect(bar.getAttribute("aria-valuenow")).toBe("62");
    expect(host.textContent).toContain("29.8 of 48.0 MB");
    await userEvent.click(button("Cancel") as HTMLButtonElement);
    expect(onCancel).toHaveBeenCalledOnce();
  });

  it("is indeterminate when the host didn't say the size", () => {
    const host = renderIn(<WholeFileDownload loaded={3 * 1024 * 1024} onCancel={() => {}} />);
    expect(host.querySelector("[role=progressbar]")?.hasAttribute("aria-valuenow")).toBe(false);
    expect(host.textContent).toContain("3.0 MB");
  });
});

describe("DebugMenu", () => {
  it("lists the backends, checks the current one, and switches", async () => {
    const onBackendChange = vi.fn();
    renderIn(<DebugMenu backend="pdfium" onBackendChange={onBackendChange} keys="other" />);
    await userEvent.click(button("Debug") as HTMLButtonElement);
    await frame();
    const items = [...document.querySelectorAll("[role=menuitem]")];
    expect(items.map((item) => item.textContent)).toEqual(["Render with PDFium (in use)", "Render with hayro"]);
    expect(items[0]?.querySelector("svg")).not.toBeNull();
    await userEvent.click(items[1] as HTMLElement);
    expect(onBackendChange).toHaveBeenCalledWith("hayro");
  });
});

describe("OpenDropZone's failures", () => {
  it("says a file couldn't be read when the platform can't give it", async () => {
    const platform = fakePlatform();
    const failing = { ...platform, openFiles: () => Promise.reject(new DOMException("blocked", "SecurityError")) };
    const reader = new ReaderController(failing, async () => ({ pageCount: 1 }));
    renderIn(
      <PlatformProvider platform={failing}>
        <OpenDropZone reader={reader} keys="other" />
      </PlatformProvider>,
    );
    await userEvent.click(button("Choose a file") as HTMLButtonElement);
    await expect.poll(() => document.querySelector("[role=alert]")?.textContent).toContain("couldn't be read");
  });

  it("leaves an open's failure to the reader rather than calling the file unreadable", async () => {
    const report = { name: "report.pdf", size: 5, read: async () => new Uint8Array(), writable: false };
    const platform = fakePlatform({ picked: [report] });
    const reader = new ReaderController(platform, () =>
      Promise.reject(Object.assign(new Error(), { code: "not-pdf" })),
    );
    renderIn(
      <PlatformProvider platform={platform}>
        <OpenDropZone reader={reader} keys="other" />
      </PlatformProvider>,
    );
    await userEvent.click(button("Choose a file") as HTMLButtonElement);
    await expect.poll(() => reader.getState().phase).toBe("error");
    expect(document.querySelector("[role=alert]")).toBeNull();
  });
});
