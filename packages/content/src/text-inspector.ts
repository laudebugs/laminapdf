// What the Paragraph inspector shows of the lines of the page's own text that Edit text has picked
// (Paper A04), and what each of its fields does: one change, one op, one undo step. Apart from the
// DOM, so the notice and the facts it reads off a run can be tested in Node.

import type { ContentTextRun } from "@laminapdf/sdk";
import type { OpenFontOffer, ParagraphInspectorProps, ParagraphNotice } from "@laminapdf/ui/editing";
import { laterList, laterMessage } from "@laminapdf/ui/editing";
import type { ContentController } from "./controller.ts";
import { excerptOf } from "./excerpt.ts";
import { isSubsetFont, type OpenMatch } from "./fonts/open-fonts.ts";
import { fontOptions, rgbOfPaint } from "./inspector-props.ts";
import type { TextPick, TextTyping } from "./text-edit.ts";
import {
  fontFacts,
  isEditable,
  REASONS,
  readableFont,
  standardFor,
  substitutedCharacters,
  substituteFont,
  type TextPlan,
} from "./text-runs.ts";

/** What the inspector needs besides the pick. */
export interface TextInspectorOptions {
  readonly typing: TextTyping | undefined;
  readonly locked: string | undefined;
  /**
   * The controller's `known`, which changes with the fonts the font select lists. They are read
   * through `controller`, so the React Compiler, which memoises this call on its arguments, would
   * keep a stale list without it; the function needn't read it.
   */
  readonly known: number;
}

/** The words that say why text can't be edited in place: the engine's reason, in the catalogue's sentence. */
function refusalBody(reason: string): string {
  const known = (REASONS as readonly string[]).includes(reason);
  return known
    ? laterMessage(`content.text.refused.${reason as "type3-font"}`)
    : laterMessage("content.text.refused.other", { reason });
}

/** The notice for the plan of the text being typed: a substitution, a font that didn't load or a character no font has. */
function noticeOf(plan: TextPlan | undefined, shown: boolean): ParagraphNotice | undefined {
  if (plan?.kind === "substituted") {
    const characters = substitutedCharacters(plan.substitutions);
    const quoted = laterList(characters.map((c) => `“${c}”`));
    return {
      tone: "warning",
      title: laterMessage(
        characters.length === 1 ? "content.text.substitution.title" : "content.text.substitutions.title",
        { count: characters.length },
      ),
      body: `${laterMessage("content.text.substitution.body", {
        characters: quoted,
        them: laterMessage(
          characters.length === 1 ? "content.text.substitution.them.one" : "content.text.substitution.them.many",
        ),
        font: substituteFont(plan.substitutions) ?? "",
      })}${shown ? "" : ` ${laterMessage("content.text.substitution.confirm")}`}`,
    };
  }
  if (plan?.kind === "unloaded") {
    return {
      tone: "warning",
      title: laterMessage("content.text.unloaded.title"),
      body: laterMessage("content.text.unloaded.body"),
    };
  }
  if (plan?.kind === "missing") {
    const quoted = laterList(plan.characters.map((c) => `“${c}”`));
    return {
      tone: "warning",
      title: laterMessage("content.text.missing.title", { characters: quoted }),
      body: laterMessage("content.text.missing.body"),
    };
  }
  return undefined;
}

/** Why the picked text can't be edited in place: no line of it can be, or the engine refused the text typed. */
function refusalReason(pick: TextPick, plan: TextPlan | undefined): string | undefined {
  if (plan?.kind === "refused") return plan.reason;
  if (pick.runs.some(isEditable)) return undefined;
  const why = pick.runs[0]?.readOnly;
  return why === undefined || why === null ? undefined : String(why);
}

/** The licences the open-fonts mirror takes, in words. */
const LICENCE_WORDS = ["OFL-1.1", "Apache-2.0", "MIT"] as const;

/** A licence's name in words, or its SPDX id for one the catalogue doesn't name. */
function licenceWords(licence: string): string {
  const known = LICENCE_WORDS.find((id) => id === licence);
  return known === undefined ? licence : laterMessage(`content.openFont.licence.${known}`);
}

/** The bundled font that looks closest to the standard font a font name is nearest. */
const NEAR_BUNDLED = { helvetica: "lamina-sans", times: "newsreader", courier: "jetbrains-mono" } as const;

/** The mirror's font the run is set in, once got whole: what the font select's first option says. */
function wholeFontOf(controller: ContentController, run: ContentTextRun | undefined): OpenMatch | undefined {
  const match = run === undefined ? undefined : controller.openFonts.match(run.fontName);
  return match !== undefined && controller.openFonts.state(match)?.kind === "ready" ? match : undefined;
}

/**
 * The offer of the run's font whole (the open fonts canvas, direction A): for a subset of a font
 * the mirror has, Get it, its progress, then Ready until Done; for a subset of one it hasn't,
 * once typing needs letters the file lacks, a font file or a bundled font that looks close.
 */
function openFontOffer(
  controller: ContentController,
  run: ContentTextRun | undefined,
  plan: TextPlan | undefined,
): OpenFontOffer | undefined {
  if (run === undefined || !isEditable(run) || !isSubsetFont(run.fontName) || !controller.openFonts.indexed) {
    return undefined;
  }
  const match = controller.openFonts.match(run.fontName);
  if (match === undefined) {
    if (plan?.kind !== "substituted" && plan?.kind !== "missing") return undefined;
    const nearId = NEAR_BUNDLED[standardFor(run.fontName)];
    const near = controller.registry.get(nearId);
    return {
      kind: "closed",
      family: readableFont(run.fontName),
      onAddFont: () => void controller.addFont(),
      ...(near === undefined
        ? {}
        : {
            near: {
              family: near.family,
              onUse: () => void controller.chooseFont(nearId, (fontId) => void controller.text.setFont(fontId)),
            },
          }),
    };
  }
  const family = match.family.family;
  const get = () => void controller.getOpenFont(match);
  const state = controller.openFonts.state(match);
  switch (state?.kind) {
    case undefined:
      return { kind: "found", family, licence: licenceWords(match.family.licence), onGet: get };
    case "getting":
      return {
        kind: "getting",
        family,
        done: state.done,
        total: state.total,
        onCancel: () => controller.cancelOpenFont(match),
      };
    case "ready":
      return controller.openFontDone(family)
        ? undefined
        : { kind: "ready", family, onDone: () => controller.doneWithOpenFont(family) };
    case "failed":
      return { kind: "failed", family, onGet: get };
  }
}

/** The fields that style the picked lines: font, size, Bold, Italic, Underline, alignment and colour. */
function styleProps(
  controller: ContentController,
  first: ContentTextRun | undefined,
): Pick<ParagraphInspectorProps, "font" | "size" | "bold" | "italic" | "onUnderline" | "onAlign" | "onColour"> {
  const tool = controller.text;
  const facts = fontFacts(first?.fontName ?? "");
  const whole = wholeFontOf(controller, first);
  return {
    font: {
      options: [
        {
          id: "file",
          label:
            whole === undefined
              ? laterMessage("content.text.fontInFile")
              : laterMessage("content.text.wholeFont", { family: whole.family.family }),
        },
        ...fontOptions(controller, "file").filter((o) => o.id !== "file"),
      ],
      onChange: (id) => void controller.chooseFont(id, (fontId) => void tool.setFont(fontId)),
      onAddFont: () => void controller.addFont(),
    },
    size: { value: first?.fontSize ?? 12, onChange: (size) => void tool.style({ size }) },
    bold: { value: facts.bold, onChange: (bold) => void tool.style({ bold }) },
    italic: { value: facts.italic, onChange: (italic) => void tool.style({ italic }) },
    onUnderline: () => void tool.style({ underline: true }),
    onAlign: (align) => void tool.style({ align }),
    onColour: (id) => void tool.style({ color: rgbOfPaint(id) }),
  };
}

/** The inspector's props for the picked lines. */
export function textInspectorProps(
  controller: ContentController,
  pick: TextPick,
  options: TextInspectorOptions,
): ParagraphInspectorProps {
  const tool = controller.text;
  const [first] = pick.runs;
  const typing = options.typing;
  const plan = typing?.plan;
  const reason = refusalReason(pick, plan);
  const one = pick.runs.length === 1 ? first : undefined;
  const notice = noticeOf(plan, typing?.shown === typing?.text);
  const openFont = openFontOffer(controller, one, plan);
  return {
    title: laterMessage("content.text.inspector"),
    context: laterMessage("content.text.context", { page: pick.page + 1 }),
    excerpt: excerptOf(pick.runs.map((r) => r.text).join(" ")),
    fileFont: laterMessage("content.text.fileFont.value", {
      font: readableFont(first?.fontName ?? ""),
      size: Math.round((first?.fontSize ?? 0) * 10) / 10,
    }),
    ...(notice === undefined ? {} : { notice }),
    ...(openFont === undefined ? {} : { openFont }),
    ...(reason === undefined
      ? {}
      : {
          refusal: {
            title: laterMessage("content.text.refused.title"),
            body: refusalBody(reason),
            detail: laterMessage("content.text.refused.detail", { reason }),
            onSelect: () => tool.selectBlock(),
          },
        }),
    ...styleProps(controller, first),
    editing: typing !== undefined,
    ...(one === undefined || !isEditable(one) ? {} : { onEdit: () => controller.editText() }),
    onDone: () => controller.finishText(),
    onRevert: () => controller.revertText(),
    deleteLabel:
      pick.runs.length > 1
        ? laterMessage("content.text.deleteTexts", { count: pick.runs.length })
        : laterMessage("content.text.deleteText"),
    onDelete: () => controller.deleteSelection(),
    ...(options.locked === undefined ? {} : { locked: options.locked }),
    notes: [
      ...(typing?.escaped === true ? [laterMessage("content.text.escapeAgain")] : []),
      laterMessage("content.text.wholeLine"),
      laterMessage("content.text.noReadBack"),
      laterMessage("content.text.history"),
    ],
  };
}
