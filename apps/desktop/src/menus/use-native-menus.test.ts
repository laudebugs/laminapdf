import {
  type CommandContext,
  type CommandId,
  createWebPlatform,
  ModeRegistry,
  ShellLayout,
  shellActions,
  type ViewerControls,
} from "@laminapdf/ui";
import { describe, expect, it, vi } from "vitest";
import { networkActions } from "../network.tsx";
import { createDesktopPlatform } from "../platform/desktop.ts";
import { desktopRegistry } from "./menus.ts";
import { menuState, runMenuCommand } from "./use-native-menus.tsx";

/** The desktop's context with `actions` and optional `layout`, viewer, open phase and checked choices. */
function context(
  actions: CommandContext["actions"] = {},
  {
    phase = "empty",
    layout,
    viewer,
    checked,
  }: {
    phase?: "empty" | "open";
    layout?: ShellLayout;
    viewer?: ViewerControls;
    checked?: CommandContext["checked"];
  } = {},
): CommandContext {
  return {
    platform: createDesktopPlatform(createWebPlatform()),
    actions,
    ...(layout === undefined ? {} : { layout }),
    ...(viewer === undefined ? {} : { viewer }),
    ...(checked === undefined ? {} : { checked }),
    reader: {
      getState: () => ({ phase }) as never,
      subscribe: () => () => undefined,
      openFromPicker: () => Promise.resolve(),
      submitPassword: () => Promise.resolve(),
    },
  };
}

const sidebar = (s: { readonly id: string }) => s.id === "view.toggle-sidebar";

describe("menuState", () => {
  it("enables what the window can run now: commands it handles, and none that needs a document", () => {
    const state = menuState(
      desktopRegistry(),
      context({ "window.new": () => undefined, "file.print": () => undefined, ...networkActions(new ShellLayout()) }),
    );
    const enabled = (id: string) => state.find((s) => s.id === id)?.enabled;
    expect(enabled("window.new")).toBe(true);
    expect(enabled("file.open")).toBe(true);
    expect(enabled("privacy.network-activity")).toBe(true);
    // Print needs a document; Find has no handler in this context.
    expect(enabled("file.print")).toBe(false);
    expect(enabled("find.open")).toBe(false);
  });

  it("enables Find, Find Next and Find Previous once the window handles them and a document is open", () => {
    const handlers = { "find.open": () => undefined, "find.next": () => undefined, "find.previous": () => undefined };
    const ids = ["find.open", "find.next", "find.previous"];
    const states = (phase: "empty" | "open") =>
      menuState(desktopRegistry(), context(handlers, { phase })).filter((s) => ids.includes(s.id));
    expect(states("open").map((s) => [s.id, s.enabled])).toEqual(ids.map((id) => [id, true]));
    // No document: nothing to search, handled or not.
    expect(states("empty").map((s) => [s.id, s.enabled])).toEqual(ids.map((id) => [id, false]));
  });

  it("enables Reader mode and its settings once the window handles them and a document is open, and ticks it while on", () => {
    const ids: CommandId[] = [
      "view.reader-mode",
      "view.reader-settings",
      "view.reader-text-smaller",
      "view.reader-text-larger",
      "view.reader-line-spacing",
      "view.reader-line-length",
      "view.reader-reset",
    ];
    const handlers = Object.fromEntries(ids.map((id) => [id, () => undefined]));
    const registry = desktopRegistry();
    const ctx = (phase: "empty" | "open", on = false) =>
      context(handlers, { phase, checked: { "view.reader-mode": on } });
    // Only Reader mode is in the native menus; the settings run from the panel and the palette.
    const states = (phase: "empty" | "open") => ids.map((id) => [id, registry.availability(id, ctx(phase)).state]);
    const reader = (on: boolean) => menuState(registry, ctx("open", on)).find((s) => s.id === "view.reader-mode");
    expect([states("open"), states("empty"), reader(false), reader(true)]).toEqual([
      ids.map((id) => [id, "available"]),
      ids.map((id) => [id, "disabled"]),
      { id: "view.reader-mode", enabled: true, checked: false },
      { id: "view.reader-mode", enabled: true, checked: true },
    ]);
  });

  it("enables nav.back and nav.forward only when the viewer's history has an entry on that side", async () => {
    let page = 0;
    const pages = [0];
    let index = 0;
    const history = {
      getState: () => ({ back: pages[index - 1], forward: pages[index + 1] }),
      subscribe: () => () => undefined,
      back: () => {
        if (index <= 0) return false;
        index -= 1;
        page = pages[index] ?? 0;
        return true;
      },
      forward: () => {
        if (index >= pages.length - 1) return false;
        index += 1;
        page = pages[index] ?? 0;
        return true;
      },
    };
    const viewer: ViewerControls = {
      getState: () => ({ pageCount: 10, currentPage: page, zoom: "fit-width", percent: 100 }),
      subscribe: () => () => undefined,
      goToPage: (target) => {
        page = target;
      },
      jumpToPage: (target) => {
        pages.splice(index + 1, pages.length, target);
        index = pages.length - 1;
        page = target;
      },
      setZoom: () => undefined,
      rotate: () => undefined,
      history,
    };
    const registry = desktopRegistry();
    const ctx = context(
      {
        "nav.back": () => {
          history.back();
        },
        "nav.forward": () => {
          history.forward();
        },
      },
      { phase: "open", viewer },
    );
    const enabled = (id: string) => menuState(registry, ctx).find((s) => s.id === id)?.enabled;

    expect([enabled("nav.back"), enabled("nav.forward")]).toEqual([false, false]);

    viewer.jumpToPage(4);
    expect([enabled("nav.back"), enabled("nav.forward")]).toEqual([true, false]);

    runMenuCommand(registry, ctx, { id: "nav.back" });
    await vi.waitFor(() => expect(page).toBe(0));
    expect([enabled("nav.back"), enabled("nav.forward")]).toEqual([false, true]);

    runMenuCommand(registry, ctx, { id: "nav.forward" });
    await vi.waitFor(() => expect(page).toBe(4));
    expect([enabled("nav.back"), enabled("nav.forward")]).toEqual([true, false]);
  });

  it("keeps Focus mode disabled with no document open even when handled", () => {
    const layout = new ShellLayout();
    const actions = shellActions(layout, new ModeRegistry(), { rail: false });
    const state = menuState(desktopRegistry(), context(actions, { phase: "empty", layout }));
    expect(state.find((s) => s.id === "view.focus-mode")).toEqual({
      id: "view.focus-mode",
      enabled: false,
      checked: false,
    });
    expect(state.find((s) => s.id === "view.toggle-sidebar")?.enabled).toBe(false);
  });

  it("offers the sidebar only with rail tabs and a document open, and ticks it while it is open", async () => {
    const registry = desktopRegistry();
    const withoutRail = new ShellLayout();
    const none = shellActions(withoutRail, new ModeRegistry(), { rail: false });
    expect(menuState(registry, context(none, { phase: "open", layout: withoutRail })).find(sidebar)).toEqual({
      id: "view.toggle-sidebar",
      enabled: false,
      checked: false,
    });
    const layout = new ShellLayout();
    const ctx = context(shellActions(layout, new ModeRegistry(), { rail: true }), { phase: "open", layout });
    expect(menuState(registry, ctx).find(sidebar)).toEqual({
      id: "view.toggle-sidebar",
      enabled: true,
      checked: false,
    });
    expect(
      menuState(
        registry,
        context(shellActions(layout, new ModeRegistry(), { rail: true }), { phase: "empty", layout }),
      ).find(sidebar)?.enabled,
    ).toBe(false);
    runMenuCommand(registry, ctx, { id: "view.toggle-sidebar" });
    await vi.waitFor(() => expect(layout.getState().rail.open).toBe(true));
    expect(menuState(registry, ctx).find(sidebar)).toEqual({ id: "view.toggle-sidebar", enabled: true, checked: true });
  });

  it("enables Focus mode with a document open, ticks it while on, and keeps the sidebar disabled", async () => {
    const layout = new ShellLayout();
    const actions = shellActions(layout, new ModeRegistry(), { rail: false });
    const ctx = context(actions, { phase: "open", layout });
    const registry = desktopRegistry();
    const before = menuState(registry, ctx);
    expect(before.find((s) => s.id === "view.focus-mode")).toEqual({
      id: "view.focus-mode",
      enabled: true,
      checked: false,
    });
    expect(before.find((s) => s.id === "view.toggle-sidebar")?.enabled).toBe(false);
    runMenuCommand(registry, ctx, { id: "view.focus-mode" });
    await vi.waitFor(() => expect(layout.getState().focus).toBe(true));
    expect(menuState(registry, ctx).find((s) => s.id === "view.focus-mode")).toEqual({
      id: "view.focus-mode",
      enabled: true,
      checked: true,
    });
    runMenuCommand(registry, ctx, { id: "view.focus-mode" });
    await vi.waitFor(() => expect(layout.getState().focus).toBe(false));
    expect(menuState(registry, ctx).find((s) => s.id === "view.focus-mode")).toEqual({
      id: "view.focus-mode",
      enabled: true,
      checked: false,
    });
  });

  it("enables theme, accent, page appearance and page layout with their current choice", () => {
    const state = menuState(
      desktopRegistry(),
      context(
        {
          "view.theme": () => undefined,
          "view.accent": () => undefined,
          "view.page-appearance": () => undefined,
          "view.page-layout": () => undefined,
        },
        {
          checked: {
            "view.theme": "dark",
            "view.accent": "plum",
            "view.page-appearance": "sepia",
            "view.page-layout": "two-up",
          },
        },
      ),
    );
    const entry = (id: string) => state.find((s) => s.id === id);
    expect(entry("view.theme")).toEqual({ id: "view.theme", enabled: true, checked: "dark" });
    expect(entry("view.accent")).toEqual({ id: "view.accent", enabled: true, checked: "plum" });
    expect(entry("view.page-appearance")).toEqual({ id: "view.page-appearance", enabled: true, checked: "sepia" });
    expect(entry("view.page-layout")).toEqual({ id: "view.page-layout", enabled: true, checked: "two-up" });
  });
});

describe("runMenuCommand", () => {
  it("runs view choice commands through the registry with the menu's argument", async () => {
    const theme = vi.fn();
    const accent = vi.fn();
    const pageAppearance = vi.fn();
    const ctx = context({
      "view.theme": theme,
      "view.accent": accent,
      "view.page-appearance": pageAppearance,
    });
    const registry = desktopRegistry();
    runMenuCommand(registry, ctx, { id: "view.theme", arg: "dark" });
    runMenuCommand(registry, ctx, { id: "view.accent", arg: "green" });
    runMenuCommand(registry, ctx, { id: "view.page-appearance", arg: "high-contrast" });
    await vi.waitFor(() => {
      expect(theme).toHaveBeenCalledWith("dark");
      expect(accent).toHaveBeenCalledWith("green");
      expect(pageAppearance).toHaveBeenCalledWith("high-contrast");
    });
  });

  it("hands an action that isn't a command its argument: Move tab to window ▸", () => {
    const move = vi.fn();
    runMenuCommand(desktopRegistry(), context({ "tab.move-to-window": move }), {
      id: "tab.move-to-window",
      arg: "doc-2",
    });
    expect(move).toHaveBeenCalledWith("doc-2");
  });

  it("does nothing for a command the window can't run now", async () => {
    const print = vi.fn();
    runMenuCommand(desktopRegistry(), context({ "file.print": print }), { id: "file.print" });
    await new Promise((resolve) => setTimeout(resolve, 0));
    expect(print).not.toHaveBeenCalled();
  });
});
