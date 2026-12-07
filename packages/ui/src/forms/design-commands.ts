// Form design's commands (Paper P05, design language §10): the mode, its field tools, Select, the
// snap toggle and what acts on the selected field. Each is delegated: Form design registers its
// handler while the mode is on, so the palette lists them with a reason otherwise. Form design
// itself is a command in every mode, which switches to it.

import type { IconName } from "@laminapdf/icons";
import { delegatedCommand } from "../commands/delegated.js";
import type { CommandRegistry } from "../commands/registry.js";
import type { Command, CommandId } from "../commands/types.js";
import { laterMessage } from "../later-messages.js";

/** The tools Form design draws fields with, in toolbar order. */
export const DESIGN_TOOLS = ["text", "check", "radio", "dropdown", "list", "button", "signature", "date"] as const;

/** One of the field tools. */
export type DesignTool = (typeof DESIGN_TOOLS)[number];

/** Each tool's command, icon and what the palette also searches for. */
export const DESIGN_TOOL_ITEMS: Readonly<
  Record<DesignTool, { readonly command: CommandId; readonly icon: IconName; readonly keywords: readonly string[] }>
> = {
  text: { command: "form-design.add-text-field", icon: "text-field", keywords: ["input", "text", "box"] },
  check: { command: "form-design.add-check-box", icon: "check-box", keywords: ["tick", "check", "checkbox"] },
  radio: { command: "form-design.add-radio-group", icon: "radio-group", keywords: ["choice", "option", "radio"] },
  dropdown: { command: "form-design.add-dropdown", icon: "dropdown", keywords: ["combo", "select", "choice"] },
  list: { command: "form-design.add-list-box", icon: "list-box", keywords: ["choice", "list", "options"] },
  button: { command: "form-design.add-button", icon: "push-button", keywords: ["push", "submit", "reset"] },
  signature: { command: "form-design.add-signature-field", icon: "signed-file", keywords: ["sign", "signature"] },
  date: { command: "form-design.add-date-field", icon: "date", keywords: ["format", "calendar", "text"] },
};

/** A delegated command of Form design. */
function designCommand(
  id: CommandId,
  extra: { icon?: IconName; keywords?: readonly string[]; home?: Command["home"] },
): Command<undefined> {
  return delegatedCommand(id, {
    icon: extra.icon,
    home: [...(extra.home ?? ["form-design-toolbar"])],
    keywords: ["form", "field", "design", "author", ...(extra.keywords ?? [])],
    noSession: "form.design.unavailable",
    notInMode: "form.design.inDesign",
    // Making and changing fields is changing the content (bit 4 with bit 6, ISO 32000-2 Table 22).
    needs: "edit",
  });
}

/** Every command Form design registers. */
export function designCommands(): Command<undefined>[] {
  return [
    designCommand("form-design.open", {
      icon: "text-field",
      home: ["content-toolbar"],
      keywords: ["create", "fields", "forms"],
    }),
    designCommand("form-design.close-tool", { icon: "check", keywords: ["done", "finish", "close"] }),
    designCommand("form-design.select", { icon: "select", keywords: ["pointer", "move"] }),
    ...DESIGN_TOOLS.map((tool) => {
      const item = DESIGN_TOOL_ITEMS[tool];
      return designCommand(item.command, { icon: item.icon, keywords: item.keywords });
    }),
    // A phone isn't offered Form design (P05): More says so instead.
    {
      ...designCommand("form-design.on-larger-screen", { icon: "text-field", keywords: ["phone"] }),
      home: ["edit-menu"],
      enabled: () => laterMessage("form.design.phone.reason"),
    },
    designCommand("form-design.edit-calculation-order", { keywords: ["calculation", "order", "total", "sum"] }),
    designCommand("form-design.toggle-tab-order", {
      icon: "tab-order",
      keywords: ["tab", "order", "keyboard", "focus"],
    }),
    designCommand("form-design.set-tab-order", { keywords: ["tab", "order", "rows", "columns"] }),
    designCommand("form-design.move-tab-stop-up", { keywords: ["tab", "order", "earlier"] }),
    designCommand("form-design.move-tab-stop-down", { keywords: ["tab", "order", "later"] }),
    designCommand("form-design.use-nearby-text", { home: ["inspector"], keywords: ["label", "accessible", "tooltip"] }),
    designCommand("form-design.focus-next-unlabelled-field", {
      keywords: ["label", "accessible", "screen reader", "missing"],
    }),
    designCommand("form-design.toggle-snap", { icon: "snap-to-grid", keywords: ["grid", "align", "guides"] }),
    designCommand("form-design.detect-fields", {
      icon: "detect-fields",
      keywords: ["detect", "suggest", "find", "flat", "fillable", "automatic"],
    }),
    designCommand("form-design.accept-suggestion", { icon: "check", keywords: ["suggestion", "detect", "accept"] }),
    designCommand("form-design.reject-suggestion", { icon: "close", keywords: ["suggestion", "detect", "reject"] }),
    designCommand("form-design.accept-page-suggestions", { icon: "check", keywords: ["suggestions", "all", "page"] }),
    designCommand("form-design.reject-page-suggestions", { keywords: ["suggestions", "all", "page"] }),
    designCommand("form-design.group-as-radio-group", {
      icon: "radio-group",
      keywords: ["suggestions", "choice", "radio", "group", "merge"],
    }),
    designCommand("form-design.rename-field", { home: ["inspector"], keywords: ["name"] }),
    designCommand("form-design.set-field-label", { home: ["inspector"], keywords: ["label", "tooltip", "accessible"] }),
    designCommand("form-design.move-field", { home: ["inspector"], keywords: ["position", "size", "resize"] }),
    designCommand("form-design.duplicate-field", { icon: "copy", home: ["inspector"], keywords: ["copy"] }),
    designCommand("form-design.delete-field", { icon: "delete", home: ["inspector"], keywords: ["remove"] }),
  ];
}

/** Registers Form design's commands in `registry`; returns the function that removes them. */
export function registerDesignCommands(registry: CommandRegistry): () => void {
  const removers = designCommands().map((command) => registry.register(command as Command<unknown>));
  return () => {
    for (const remove of removers) remove();
  };
}
