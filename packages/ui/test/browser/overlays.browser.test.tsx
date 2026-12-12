import axe from "axe-core";
import { type ReactNode, useState } from "react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { userEvent } from "vitest/browser";
import { LinkPanel } from "../../src/editing.ts";
import {
  Button,
  Dialog,
  type DialogProps,
  IconButton,
  MENU_SEPARATOR,
  Menu,
  MenuHelpShown,
  type MenuNode,
  MenuTrigger,
  Popover,
  PopoverTrigger,
  Radio,
  RadioGroup,
  TextInput,
  ToastQueue,
  ToastRegion,
  Tooltip,
} from "../../src/index.ts";
import { cleanup, focused, renderIn, settled } from "./render.tsx";

afterEach(() => {
  cleanup();
  document.documentElement.removeAttribute("data-theme");
});

// Focus returns to a menu's or popover's button as it closes; WebKit does it a frame later, so
// those checks poll.
const role = (name: string) => document.querySelector(`[role=${name}]`) as HTMLElement | null;
const frame = () => new Promise((resolve) => requestAnimationFrame(resolve));

type Options = Partial<Pick<DialogProps, "role" | "returnFocusTo">> & {
  required?: boolean;
  children?: ReactNode;
  /** The opener unmounts once pressed, as a control can that goes away while its dialog is open. */
  vanish?: boolean;
};

function Opener({ required = false, children, vanish = false, ...rest }: Options) {
  const [open, setOpen] = useState(false);
  const [used, setUsed] = useState(false);
  const closing = required ? { isRequired: true as const } : { closeLabel: "Close" };
  return (
    <>
      {vanish && used ? null : (
        <Button
          onPress={() => {
            setUsed(true);
            setOpen(true);
          }}
        >
          Move pages
        </Button>
      )}
      <Button>Outside</Button>
      <Dialog
        {...rest}
        {...closing}
        isOpen={open}
        onOpenChange={setOpen}
        title="Move pages"
        description="Move pages 4–6 to a new position."
        actions={
          <>
            <Button onPress={() => setOpen(false)}>Cancel</Button>
            <Button variant="primary" onPress={() => setOpen(false)}>
              Move
            </Button>
          </>
        }
      >
        <TextInput label="Move after page" defaultValue="12" />
        {children}
      </Dialog>
    </>
  );
}

function Radios() {
  return (
    <Dialog isOpen onOpenChange={() => {}} title="Print" closeLabel="Close">
      <RadioGroup label="Pages" defaultValue="current">
        <Radio value="all">All pages</Radio>
        <Radio value="current">Current page</Radio>
      </RadioGroup>
    </Dialog>
  );
}

/** A dialog that closes by unmounting. */
function Conditional({ fallback }: { fallback: HTMLElement }) {
  const [open, setOpen] = useState(true);
  return open ? (
    <Dialog isOpen onOpenChange={setOpen} title="Move" closeLabel="Close" returnFocusTo={() => fallback} />
  ) : null;
}

async function openDialog(options: Options = {}) {
  renderIn(<Opener {...options} />);
  await userEvent.tab();
  await userEvent.keyboard("{Enter}");
  return role(options.role ?? "dialog") as HTMLElement;
}

describe("Dialog", () => {
  it("is a labelled, described modal dialog that starts focus on its first field", async () => {
    const dialog = await openDialog();
    expect(dialog.getAttribute("aria-modal") ?? dialog.closest("[aria-modal]")?.getAttribute("aria-modal")).toBe(
      "true",
    );
    const title = document.getElementById(dialog.getAttribute("aria-labelledby") ?? "");
    expect(title?.textContent).toBe("Move pages");
    expect(document.getElementById(dialog.getAttribute("aria-describedby") ?? "")?.textContent).toContain("4–6");
    await expect.poll(() => focused().tagName).toBe("INPUT");
  });

  it("traps Tab inside and makes the page behind inert", async () => {
    const dialog = await openDialog();
    for (let i = 0; i < 6; i++) {
      await userEvent.tab();
      expect(dialog.contains(focused())).toBe(true);
    }
    const outside = [...document.querySelectorAll("button")].find((b) => b.textContent === "Outside");
    expect(outside?.closest("[inert]")).not.toBeNull();
  });

  it("closes on Escape and returns focus to its opener", async () => {
    await openDialog();
    await userEvent.keyboard("{Escape}");
    // Polled: an overlay plays its exit before it leaves the page.
    await expect.poll(() => role("dialog")).toBeNull();
    // WebKit moves focus back a little after the dialog unmounts.
    await expect.poll(() => focused().textContent).toBe("Move pages");
  });

  it("closes on a scrim click, from its close button, but not when it asks a required question", async () => {
    await openDialog();
    await userEvent.click(document.querySelector(".paper-modal-overlay") as HTMLElement, { position: { x: 4, y: 4 } });
    // Polled: it plays its exit before it leaves the page.
    await expect.poll(() => role("dialog")).toBeNull();
    cleanup();

    await openDialog();
    await userEvent.click(document.querySelector("[aria-label=Close]") as HTMLElement);
    await expect.poll(() => role("dialog")).toBeNull();
    cleanup();

    const dialog = await openDialog({ required: true, role: "alertdialog" });
    expect(dialog.querySelector("[aria-label=Close]")).toBeNull();
    await userEvent.keyboard("{Escape}");
    await userEvent.click(document.querySelector(".paper-modal-overlay") as HTMLElement, { position: { x: 4, y: 4 } });
    expect(role("alertdialog")).not.toBeNull();
  });

  it("sends focus to the fallback when its opener is gone", async () => {
    const fallback = document.createElement("button");
    fallback.textContent = "Fallback";
    expect(await openDialog({ returnFocusTo: () => fallback, vanish: true })).not.toBeNull();
    document.body.append(fallback);
    await expect
      .poll(() => [...document.querySelectorAll("button")].some((b) => b.textContent === "Move pages"))
      .toBe(false);
    await userEvent.keyboard("{Escape}");
    await expect.poll(focused).toBe(fallback);
  });

  it("starts on a radio group's checked radio", () => {
    renderIn(<Radios />);
    expect((focused() as HTMLInputElement).value).toBe("current");
  });

  it("sends focus to the fallback when it closes by unmounting and its opener is gone", async () => {
    const fallback = document.createElement("button");
    document.body.append(fallback);
    renderIn(<Conditional fallback={fallback} />);
    await userEvent.keyboard("{Escape}");
    await expect.poll(focused).toBe(fallback);
  });

  it("closes a menu inside it first, then itself", async () => {
    const dialog = await openDialog({
      children: (
        <MenuTrigger>
          <Button>Position</Button>
          <Menu
            aria-label="Position"
            platform="other"
            onAction={() => {}}
            items={[
              { id: "before", label: "Before page", icon: "file" as const },
              { id: "after", label: "After page", icon: "file" as const },
            ]}
          />
        </MenuTrigger>
      ),
    });
    const position = [...dialog.querySelectorAll("button")].find((b) => b.textContent === "Position") as HTMLElement;
    position.focus();
    await userEvent.keyboard("{Enter}");
    expect(role("menu")).not.toBeNull();
    const zOf = (el: Element | null) => Number(getComputedStyle(el as Element).zIndex);
    expect(zOf(role("menu")?.closest(".paper-popover") ?? null)).toBeGreaterThan(
      zOf(document.querySelector(".paper-modal-overlay")),
    );
    await userEvent.keyboard("{Escape}");
    // Polled: it plays its exit before it leaves the page.
    await expect.poll(() => role("menu")).toBeNull();
    expect(role("dialog")).not.toBeNull();
    await expect.poll(focused).toBe(position);
    await userEvent.keyboard("{Escape}");
    await expect.poll(() => role("dialog")).toBeNull();
  });
});

const ITEMS = [
  { id: "copy", label: "Copy", icon: "copy", shortcut: { mac: "Mod+C", other: "Mod+C" } },
  { id: "rename", label: "Rename", icon: "rename" },
  { id: "export", label: "Export", icon: "file" as const, isDisabled: true, disabledReason: "Nothing to export yet" },
  { id: "delete", label: "Delete", icon: "delete", isDestructive: true },
] as const;

function MoreMenu({ onAction }: { onAction: (id: string) => void }) {
  return (
    <MenuTrigger>
      <IconButton label="More" icon="more" />
      <Menu aria-label="More" items={ITEMS} onAction={onAction} platform="other" />
    </MenuTrigger>
  );
}

describe("Menu", () => {
  it("follows the menu button pattern: Enter opens on the first item, arrows, Home, End and letters move", async () => {
    const onAction = vi.fn();
    const host = renderIn(<MoreMenu onAction={onAction} />);
    const button = host.querySelector("button") as HTMLElement;
    expect(button.getAttribute("aria-haspopup")).toBe("true");
    expect(button.getAttribute("aria-expanded")).toBe("false");
    await userEvent.tab();
    await userEvent.keyboard("{Enter}");
    expect(button.getAttribute("aria-expanded")).toBe("true");
    expect(focused().textContent).toContain("Copy");
    await userEvent.keyboard("{ArrowDown}");
    expect(focused().textContent).toContain("Rename");
    await userEvent.keyboard("{ArrowDown}");
    expect(focused().textContent).toContain("Delete");
    await userEvent.keyboard("{Home}");
    expect(focused().textContent).toContain("Copy");
    await userEvent.keyboard("{End}");
    expect(focused().textContent).toContain("Delete");
    await userEvent.keyboard("r");
    expect(focused().textContent).toContain("Rename");
    await userEvent.keyboard("{Enter}");
    expect(onAction).toHaveBeenCalledWith("rename");
    // Polled: it plays its exit before it leaves the page.
    await expect.poll(() => role("menu")).toBeNull();
    await expect.poll(focused).toBe(button);
  });

  it("shows shortcut chips and the disabled item's reason, and Escape returns focus to the button", async () => {
    const host = renderIn(<MoreMenu onAction={() => {}} />);
    await userEvent.tab();
    await userEvent.keyboard("{ArrowDown}");
    const menu = role("menu") as HTMLElement;
    expect(menu.querySelector("kbd")?.textContent).toBe("Ctrl C");
    const exportItem = [...menu.querySelectorAll("[role=menuitem]")].find((i) => i.textContent?.includes("Export"));
    expect(exportItem?.getAttribute("aria-disabled")).toBe("true");
    expect(exportItem?.textContent).toContain("Nothing to export yet");
    await userEvent.keyboard("{Escape}");
    // Polled: an overlay plays its exit before it leaves the page.
    await expect.poll(() => role("menu")).toBeNull();
    await expect.poll(focused).toBe(host.querySelector("button"));
  });
});

/** A More menu in groups: View settings, a separator, then Pages ▸ with two rotations and Print…. */
const GROUPED: readonly MenuNode<string>[] = [
  { id: "view", label: "View settings", icon: "file" as const, help: "Zoom, layout and theme" },
  MENU_SEPARATOR,
  MENU_SEPARATOR,
  {
    kind: "submenu",
    id: "pages",
    label: "Pages",
    icon: "pages",
    items: [
      { id: "rotate-right", label: "Rotate page right", icon: "file" as const },
      { id: "rotate-left", label: "Rotate page left", icon: "file" as const },
    ],
  },
  { kind: "submenu", id: "empty", label: "Nothing here", icon: "file", items: [] },
  { id: "print", label: "Print…", icon: "file" as const },
  MENU_SEPARATOR,
];

function GroupedMenu({ onAction, help = false }: { onAction: (id: string) => void; help?: boolean }) {
  return (
    <MenuHelpShown.Provider value={help}>
      <MenuTrigger>
        <IconButton label="More" icon="more" />
        <Menu aria-label="More" items={GROUPED} onAction={onAction} platform="other" />
      </MenuTrigger>
    </MenuHelpShown.Provider>
  );
}

const menus = () => [...document.querySelectorAll("[role=menu]")] as HTMLElement[];

describe("A menu in groups, with a submenu", () => {
  it("draws one separator between groups and none at either end, and drops an empty submenu", async () => {
    renderIn(<GroupedMenu onAction={() => {}} />);
    await userEvent.tab();
    await userEvent.keyboard("{Enter}");
    const menu = role("menu") as HTMLElement;
    const kinds = [...menu.children].map((child) => child.getAttribute("role"));
    expect(kinds).toEqual(["menuitem", "separator", "menuitem", "menuitem"]);
    expect(menu.textContent).not.toContain("Nothing here");
    const pages = menu.querySelector("[aria-haspopup]") as HTMLElement;
    expect(pages.textContent).toContain("Pages");
    expect(pages.getAttribute("aria-expanded")).toBe("false");
  });

  it("opens the submenu with the right arrow, closes it with the left, and runs an item chosen in it", async () => {
    const onAction = vi.fn();
    renderIn(<GroupedMenu onAction={onAction} />);
    await userEvent.tab();
    await userEvent.keyboard("{Enter}");
    await userEvent.keyboard("{ArrowDown}");
    expect(focused().textContent).toContain("Pages");
    await userEvent.keyboard("{ArrowRight}");
    await expect.poll(() => menus().length).toBe(2);
    await expect.poll(() => focused().textContent).toContain("Rotate page right");
    await userEvent.keyboard("{ArrowLeft}");
    await expect.poll(() => menus().length).toBe(1);
    await expect.poll(() => focused().textContent).toContain("Pages");
    await userEvent.keyboard("{ArrowRight}");
    await expect.poll(() => focused().textContent).toContain("Rotate page right");
    await userEvent.keyboard("{ArrowDown}");
    await userEvent.keyboard("{Enter}");
    expect(onAction).toHaveBeenCalledExactlyOnceWith("rotate-left");
    // Choosing in the submenu closes the whole menu.
    await expect.poll(() => menus().length).toBe(0);
  });

  it("opens the submenu under the pointer, beside its item, and runs the item clicked in it", async () => {
    const onAction = vi.fn();
    renderIn(<GroupedMenu onAction={onAction} />);
    await userEvent.click(document.querySelector("button") as HTMLElement);
    const pages = (role("menu") as HTMLElement).querySelector("[aria-haspopup]") as HTMLElement;
    await userEvent.hover(pages);
    await expect.poll(() => menus().length).toBe(2);
    await settled();
    const submenu = menus()[1] as HTMLElement;
    expect(submenu.getBoundingClientRect().left).toBeGreaterThanOrEqual(pages.getBoundingClientRect().right - 1);
    const left = [...submenu.querySelectorAll("[role=menuitem]")].find((i) => i.textContent?.includes("left"));
    await userEvent.click(left as HTMLElement);
    expect(onAction).toHaveBeenCalledExactlyOnceWith("rotate-left");
    await expect.poll(() => menus().length).toBe(0);
  });

  it("shows an item's help only while descriptions in menus are on, in a wider menu", async () => {
    renderIn(<GroupedMenu onAction={() => {}} />);
    await userEvent.tab();
    await userEvent.keyboard("{Enter}");
    expect(role("menu")?.textContent).not.toContain("Zoom, layout and theme");
    expect(role("menu")?.getBoundingClientRect().width).toBeLessThan(300);
    cleanup();
    renderIn(<GroupedMenu onAction={() => {}} help />);
    await userEvent.tab();
    await userEvent.keyboard("{Enter}");
    const view = focused();
    const line = view.querySelector(".paper-menu-reason") as HTMLElement;
    expect(line.textContent).toBe("Zoom, layout and theme");
    // Settled first: the menu grows from 0.97 as it opens.
    await settled();
    expect(role("menu")?.getBoundingClientRect().width).toBeGreaterThanOrEqual(320);
    expect(view.getAttribute("aria-describedby")).toContain(line.id);
  });
});

describe("A disabled item's reason", () => {
  it("wraps within the menu's width instead of widening it", async () => {
    const reason =
      "This file's permissions don't allow inserting, rotating or deleting pages. Enter its permissions password (Protection in the status bar) to lift its limits.";
    renderIn(
      <MenuTrigger>
        <IconButton label="More" icon="more" />
        <Menu
          aria-label="More"
          items={[
            { id: "print", label: "Print…", icon: "file" as const },
            {
              id: "rotate",
              label: "Rotate page right",
              icon: "file" as const,
              isDisabled: true,
              disabledReason: reason,
            },
          ]}
          onAction={() => {}}
          platform="other"
        />
      </MenuTrigger>,
    );
    await userEvent.tab();
    await userEvent.keyboard("{Enter}");
    const menu = role("menu") as HTMLElement;
    // The 260 px menu width, plus a little for the popover's padding and border.
    expect(menu.getBoundingClientRect().width).toBeLessThan(300);
  });
});

describe("A menu taller than the window", () => {
  it("scrolls inside its border instead of spilling past it", async () => {
    const items = Array.from({ length: 40 }, (_, n) => ({
      id: `item-${n}`,
      label: `Item ${n + 1}`,
      icon: "file" as const,
    }));
    renderIn(
      <MenuTrigger>
        <IconButton label="More" icon="more" />
        <Menu aria-label="More" items={items} onAction={() => {}} platform="other" />
      </MenuTrigger>,
    );
    await userEvent.tab();
    await userEvent.keyboard("{Enter}");
    const menu = role("menu") as HTMLElement;
    const popover = menu.closest(".paper-popover") as HTMLElement;
    await userEvent.keyboard("{End}");
    // Settled first: the menu slides in as it opens.
    await settled();
    const last = focused().getBoundingClientRect();
    const box = popover.getBoundingClientRect();
    expect(box.bottom, "popover inside the window").toBeLessThanOrEqual(window.innerHeight);
    expect(last.bottom, "last item inside the popover").toBeLessThanOrEqual(box.bottom);
    expect(last.top, "last item inside the popover").toBeGreaterThanOrEqual(box.top);
  });

  it("keeps each item's full height, so a disabled item's reason never runs over the next item", async () => {
    const reason = "This file's permissions don't allow inserting, rotating or deleting pages.";
    const items = Array.from({ length: 40 }, (_, n) =>
      n % 2 === 0
        ? { id: `item-${n}`, label: `Item ${n + 1}`, icon: "file" as const, isDisabled: true, disabledReason: reason }
        : { id: `item-${n}`, label: `Item ${n + 1}`, icon: "file" as const },
    );
    renderIn(
      <MenuTrigger>
        <IconButton label="More" icon="more" />
        <Menu aria-label="More" items={items} onAction={() => {}} platform="other" />
      </MenuTrigger>,
    );
    await userEvent.tab();
    await userEvent.keyboard("{Enter}");
    await settled();
    const menu = role("menu") as HTMLElement;
    // The case the fix is for: the menu is taller than the window, so it scrolls.
    expect(menu.scrollHeight).toBeGreaterThan(menu.clientHeight);
    // Boxes are fractional, and a reason may end within half a pixel of its row's edge.
    const SUBPIXEL_SLACK = 0.5;
    const rows = [...menu.querySelectorAll<HTMLElement>(".paper-menu-item")];
    // A row as tall as what it holds: its reason ends inside it, and the next row starts after it.
    const overlapping = rows.filter((row, n) => {
      const rowBox = row.getBoundingClientRect();
      const reasonBox = row.querySelector(".paper-menu-reason")?.getBoundingClientRect();
      const nextBox = rows[n + 1]?.getBoundingClientRect();
      const reasonSpills = reasonBox !== undefined && reasonBox.bottom > rowBox.bottom + SUBPIXEL_SLACK;
      const nextOverlaps = nextBox !== undefined && nextBox.top < rowBox.bottom - SUBPIXEL_SLACK;
      return reasonSpills || nextOverlaps;
    });
    expect(overlapping.map((row) => row.textContent ?? "")).toEqual([]);
  });
});

describe("Popover", () => {
  it("opens a named dialog from its button and closes on Escape", async () => {
    const host = renderIn(
      <PopoverTrigger>
        <Button>View</Button>
        <Popover aria-label="View settings">
          <Button>Fit width</Button>
        </Popover>
      </PopoverTrigger>,
    );
    await userEvent.tab();
    await userEvent.keyboard("{Enter}");
    expect(role("dialog")?.getAttribute("aria-label")).toBe("View settings");
    await userEvent.keyboard("{Escape}");
    // Polled: an overlay plays its exit before it leaves the page.
    await expect.poll(() => role("dialog")).toBeNull();
    await expect.poll(focused).toBe(host.querySelector("button"));
  });
});

describe("the layer stack", () => {
  it("closes the innermost layer on Escape even when focus is outside it", async () => {
    renderIn(
      <PopoverTrigger>
        <Button>View</Button>
        <Popover aria-label="View settings">
          <Button>Fit width</Button>
        </Popover>
      </PopoverTrigger>,
    );
    await userEvent.tab();
    await userEvent.keyboard("{Enter}");
    expect(role("dialog")).not.toBeNull();
    (document.activeElement as HTMLElement).blur();
    expect(document.activeElement).toBe(document.body);
    await userEvent.keyboard("{Escape}");
    // Polled: an overlay plays its exit before it leaves the page.
    await expect.poll(() => role("dialog")).toBeNull();
  });
});

describe("Tooltip", () => {
  it("shows at once on keyboard focus, with the shortcut chip, and Escape hides it", async () => {
    renderIn(
      <Tooltip text="Find in document" shortcut={{ mac: "Mod+F", other: "Mod+F" }} platform="mac">
        <IconButton label="Find in document" icon="find" />
      </Tooltip>,
    );
    await userEvent.tab();
    const tip = role("tooltip");
    expect(Number(getComputedStyle(tip as HTMLElement).zIndex)).toBe(50);
    expect(tip?.textContent).toBe("Find in document⌘F");
    expect(focused().getAttribute("aria-describedby")).toBe(tip?.id);
    await userEvent.keyboard("{Escape}");
    // Polled: an overlay plays its exit before it leaves the page.
    await expect.poll(() => role("tooltip")).toBeNull();
  });
});

describe("ToastRegion", () => {
  it("is a polite live region before any toast, and shows the newest three at the bottom", () => {
    const queue = new ToastQueue();
    const host = renderIn(<ToastRegion queue={queue} aria-label="Notifications" />);
    const live = host.querySelector("[role=status]") as HTMLElement;
    expect(live.childElementCount).toBe(0);
    for (const message of ["One", "Two", "Three", "Four"]) queue.add({ message, timeout: 60_000 });
    return new Promise<void>((resolve) => {
      requestAnimationFrame(() => {
        expect([...live.children].map((c) => c.textContent)).toEqual(["Two", "Three", "Four"]);
        resolve();
      });
    });
  });

  it("removes a toast after its timeout, unless the region is hovered", async () => {
    const queue = new ToastQueue();
    const host = renderIn(<ToastRegion queue={queue} aria-label="Notifications" />);
    const messages = () => [...host.querySelectorAll(".paper-toast")].map((t) => t.textContent);
    // The region is hovered before the timed toast exists, so its timer never starts unpaused: a
    // busy runner can't let it run out before the hover lands. The endless toast is what to hover.
    queue.add({ message: "Update ready", timeout: Number.POSITIVE_INFINITY });
    await frame();
    const anchor = host.querySelector(".paper-toast") as HTMLElement;
    await userEvent.hover(anchor);
    queue.add({ message: "Copied", timeout: 100 });
    await frame();
    await new Promise((r) => setTimeout(r, 300));
    expect(messages()).toEqual(["Update ready", "Copied"]);
    await userEvent.unhover(anchor);
    await expect.poll(messages, { timeout: 4000 }).toEqual(["Update ready"]);
  });

  it("runs the action from the keyboard and dismisses the toast; a handle dismisses too", async () => {
    const queue = new ToastQueue();
    const onUndo = vi.fn();
    const host = renderIn(<ToastRegion queue={queue} aria-label="Notifications" />);
    queue.add({ message: "Highlight deleted", action: { label: "Undo", onPress: onUndo }, timeout: 60_000 });
    const handle = queue.add({ message: "Copied", timeout: 60_000 });
    await frame();
    await userEvent.tab();
    expect(focused().textContent).toBe("Undo");
    await userEvent.keyboard("{Enter}");
    expect(onUndo).toHaveBeenCalledOnce();
    handle.dismiss();
    await frame();
    // Polled: it plays its exit before it leaves the page.
    await expect.poll(() => host.querySelector(".paper-toast")).toBeNull();
  });

  it("keeps an endless toast, and resumes the timers once a pressed action takes focus away", async () => {
    const queue = new ToastQueue();
    const host = renderIn(
      <>
        <Button>Before</Button>
        <ToastRegion queue={queue} aria-label="Notifications" />
      </>,
    );
    // The pointer on Before, off the region: a hover left over from a failed test would pause
    // the timers this test waits for.
    await userEvent.hover(host.querySelector("button") as HTMLElement);
    queue.add({ message: "Update ready", timeout: Number.POSITIVE_INFINITY });
    queue.add({ message: "Highlight deleted", action: { label: "Undo", onPress: () => {} }, timeout: 60_000 });
    await frame();
    await userEvent.tab();
    await userEvent.tab();
    expect(focused().textContent).toBe("Undo");
    await userEvent.keyboard("{Enter}");
    await expect.poll(() => focused().textContent).toBe("Before");
    // Polled, not slept: the timers resume, but a busy runner can take longer than any fixed wait.
    // The queue is polled, not the page, which may not show "Copied" yet when the poll first looks.
    queue.add({ message: "Copied", timeout: 100 });
    await expect.poll(() => queue.entries().length, { timeout: 4000 }).toBe(1);
    await frame();
    expect([...host.querySelectorAll(".paper-toast")].map((t) => t.textContent)).toEqual(["Update ready"]);
  });

  it("sits above dialogs and menus, and stays reachable while a dialog is open", async () => {
    const queue = new ToastQueue();
    renderIn(
      <>
        <Opener />
        <ToastRegion queue={queue} aria-label="Notifications" />
      </>,
    );
    await userEvent.tab();
    await userEvent.keyboard("{Enter}");
    queue.add({ message: "Saved", timeout: 60_000 });
    await frame();
    const region = document.querySelector(".paper-toast-region") as HTMLElement;
    expect(region.closest("[inert]")).toBeNull();
    const z = (el: Element | null) => Number(getComputedStyle(el as Element).zIndex);
    expect(z(region)).toBeGreaterThan(z(document.querySelector(".paper-modal-overlay")));
    // A menu in the dialog sits between the two.
    cleanup();
    renderIn(
      <>
        <MoreMenu onAction={() => {}} />
        <ToastRegion queue={queue} aria-label="Notifications" />
      </>,
    );
    await userEvent.tab();
    await userEvent.keyboard("{Enter}");
    const menu = role("menu")?.closest(".paper-popover") ?? null;
    expect(z(menu)).toBe(50);
    expect(z(document.querySelector(".paper-toast-region"))).toBeGreaterThan(z(menu));
  });
});

describe.each(["light", "dark", "high-contrast"] as const)("axe with each overlay open, %s theme", (theme) => {
  const check = async (rules: axe.RuleObject = {}) => {
    // Overlays fade in: axe measures contrast once they have, not through a half-faded one.
    await settled();
    const result = await axe.run(document.body, {
      runOnly: { type: "tag", values: ["wcag2a", "wcag2aa", "wcag21a", "wcag21aa", "wcag22aa"] },
      rules,
    });
    expect(result.violations.map((v) => `${v.id}: ${v.nodes.map((n) => n.target.join(" ")).join(", ")}`)).toEqual([]);
  };

  it("dialog", async () => {
    document.documentElement.dataset.theme = theme;
    await openDialog();
    await check();
  });

  it("menu", async () => {
    document.documentElement.dataset.theme = theme;
    renderIn(<MoreMenu onAction={() => {}} />, { theme });
    await userEvent.tab();
    await userEvent.keyboard("{Enter}");
    // axe's experimental label-content-name-mismatch wants an item's name to hold every visible
    // character; a menu item's shortcut chip and disabled reason are its description instead,
    // which this checks directly.
    for (const item of document.querySelectorAll("[role=menuitem]")) {
      const described = (item.getAttribute("aria-describedby") ?? "")
        .split(" ")
        .map((id) => document.getElementById(id));
      for (const extra of item.querySelectorAll("kbd, .paper-menu-reason")) expect(described).toContain(extra);
    }
    await check({ "label-content-name-mismatch": { enabled: false } });
  });

  it("menu with a separator, help lines and an open submenu", async () => {
    document.documentElement.dataset.theme = theme;
    renderIn(<GroupedMenu onAction={() => {}} help />, { theme });
    await userEvent.tab();
    await userEvent.keyboard("{Enter}");
    await userEvent.keyboard("{ArrowDown}");
    await userEvent.keyboard("{ArrowRight}");
    await expect.poll(() => menus().length).toBe(2);
    // As above: the help line is the item's description, not part of its name.
    await check({ "label-content-name-mismatch": { enabled: false } });
  });

  it("tooltip and toasts", async () => {
    document.documentElement.dataset.theme = theme;
    const queue = new ToastQueue();
    renderIn(
      <>
        <Tooltip text="Find in document">
          <IconButton label="Find in document" icon="find" />
        </Tooltip>
        <ToastRegion queue={queue} aria-label="Notifications" />
      </>,
      { theme },
    );
    queue.add({ message: "Copied", action: { label: "Undo", onPress: () => {} }, timeout: 60_000 });
    await userEvent.tab();
    await check();
  });
});

describe("LinkPanel", () => {
  it("adds no second banner to a page whose top bar is its banner", async () => {
    // A dialog's role drops the section's scope, so a <header> in it would read as the page's banner.
    renderIn(
      <>
        <header>Top bar</header>
        <LinkPanel anchor={() => ({ top: 40, left: 40, width: 80, height: 20 })} onDismiss={() => {}}>
          <p>Where the link goes</p>
        </LinkPanel>
      </>,
    );
    await expect.poll(() => role("dialog")).not.toBeNull();
    const { violations } = await axe.run(document.body, {
      runOnly: ["landmark-no-duplicate-banner", "landmark-unique"],
    });
    expect(violations.map((v) => v.id)).toEqual([]);
  });
});
