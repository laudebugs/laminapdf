// Edits on screen (E1 plan §6) and saving them (§7). PDFium draws the pages from the bytes it
// opened, so an edit to Lamina PDF's model reaches the screen as bytes: after a transaction that
// touched pages, the model writes a copy of every edit since the last save, as one revision
// appended to the saved file (`drawCopy`: the model isn't rebased, so a later save's plan still
// sees every change), and the backend opens the file with it. The new render document replaces the old one
// only once it is open, so a failure leaves the pages drawn as they were. The worker runs one call
// at a time, so no render runs while the documents are swapped: a render answered before this call
// drew the old file, one answered after it draws the new one.
//
// A save is a copy too (`copyEdits`), which the page writes where the file lives; only once that
// worked does the model adopt it as its saved file (`adoptEdits`), so a failed write leaves every
// edit unsaved.

import { isRenderError, type RenderDocument, type RenderOpenOptions, type RenderSource } from "@laminapdf/render";
import type {
  AddedObject,
  AnnotFont,
  ContentsPlacement,
  ContentTextRun,
  Document,
  DocumentMetadata,
  ImportCommentsOptions,
  ImportSummary,
  ObjectRef,
  Op,
  PageBoxesRead,
  PageInfo,
  PageLabelRange,
  PageMarkInfo,
  PageObject,
  PathDetails,
  PlannedSave,
  ReplacementPlan,
  Reverted,
  SanitiseCategory,
  SanitiseReport,
  SaveOptions,
  SaveReport,
  TextEditReport,
  TextReplacement,
  TextRunRef,
  Violation,
  XmpText,
} from "@laminapdf/sdk";
import { Font, LaminaPdfError, layOutContentsPage, loadText } from "@laminapdf/sdk";
import type {
  ContentsInsert,
  ContentsPreview,
  EditedCopy,
  EditHistory,
  EditResult,
  EditStep,
  Forbidden,
  ImportedComments,
  ImportedFile,
  ReplayedStep,
  RevertedStep,
  SavedCopy,
} from "../protocol.js";
import { forgetAnnotations } from "./annotations.js";
import {
  current,
  currentBackend,
  type EditAction,
  type EditState,
  filling,
  followEdit,
  forbiddenBy,
  keepKeys,
  type Open,
  rebaseReopen,
  switchToTextCopy,
  textModel,
} from "./document.js";
import { forgetSummary } from "./extraction.js";
import { forgetSearch } from "./find.js";
import { needsFor, refusedTool } from "./forbidden.js";
import { forgetForm } from "./forms.js";
import { forgetLinks } from "./navigation.js";
import {
  clearHistory,
  clearRedo,
  historyOf,
  markSaved,
  type Outcome,
  orderOf,
  type PageOrder,
  placed,
  record,
  removeStep,
  restore,
  type Session,
  snapshot,
  stepBack,
  walkTo,
} from "./session.js";
import { forgetText } from "./text.js";

/** Why an edit that failed left the model and the pages drawn apart: the document must be opened again. */
const DIVERGED = "an edit failed and couldn't be undone: the document and the pages drawn may differ; open it again";

/** The error a diverged document's edits are refused with (`edit-diverged`), so callers can tell it by its code. */
function diverged(cause?: unknown): LaminaPdfError<"edit-diverged"> {
  return new LaminaPdfError(
    {
      code: "edit-diverged",
      kind: "state",
      message: DIVERGED,
      hint: "open the document again: the edits since the last save can't be trusted",
      docsUrl: "https://docs.laminapdf.com/reference/codes/edit-diverged/",
    },
    cause === undefined ? undefined : { cause },
  );
}

/**
 * Throws `edit-forbidden` when the file's permissions don't allow `needs` for the password that
 * opened it (ISO 32000-2 Table 22). The library itself doesn't enforce the limits (E11 plan
 * §10.2); the editor does, here, so no gesture or call gets round the tools it disables. The
 * permissions password, once given, lifts them (`forbiddenBy` reads the model, which then counts as
 * opened with it).
 */
function permitted(opened: Open, needs: readonly Forbidden[]): void {
  const tool = refusedTool(needs, forbiddenBy(opened.model));
  if (tool === undefined) return;
  throw new LaminaPdfError({
    code: "edit-forbidden",
    kind: "security",
    message: `the file's permissions don't allow this edit (${tool})`,
    hint: "give the file's permissions password (authenticateOwner), which lifts its limits, then edit again",
    docsUrl: "https://docs.laminapdf.com/reference/codes/edit-forbidden/",
  });
}

/** What `change` needs the file to allow: each op's tool, a contents page's (a page), an import's (comments). */
function needsOf(change: Change): Forbidden[] {
  if (change.contents !== undefined) return ["organise"];
  if (change.imported !== undefined) return ["comment"];
  return change.ops.flatMap((op) => needsFor(op));
}

/** The edit session's history of document `id`. */
export function editHistory(id: number): EditHistory {
  const { edit } = current(id);
  return historyOf(edit.session, edit.diverged, edit.order);
}

/** Throws why document `opened` can't take an edit, undo or redo now, if it can't. */
function editable(opened: Open): void {
  if (opened.edit.diverged) throw diverged();
}

/**
 * Makes document `id` edit in a copy that lays out text boxes, keeping its history: in the text
 * module (any font) when `text` is set, else the extract module (Helvetica, Times and Courier).
 * A document opened before those modules loaded is in the base module, which refuses text boxes.
 *
 * @throws a diverged document's error; when the file's bytes were let go; the
 *   module's load error.
 */
export function editInTextCopy(text: boolean, id: number): Promise<void> {
  const opened = current(id);
  return serial(opened, async () => {
    editable(opened);
    await switchToTextCopy(opened, text);
  });
}

/**
 * Applies `ops` to document `id`'s model as one transaction; when it touched pages, writes the
 * edit and draws those pages from it from now on. The edit session records it as a step named
 * `label`; an edit that changed nothing records none.
 *
 * @throws the op's error (nothing changed); a save or reopen error, after the transaction is
 *   undone, so the model again matches what is drawn; an error saying the document must be opened
 *   again when that undo failed too, and for every edit after it.
 */
export function applyEdit(
  ops: readonly Op[],
  id: number,
  signal: AbortSignal,
  label = describe(ops),
): Promise<EditResult> {
  return serial(current(id), () => apply({ ops }, id, signal, label));
}

/** One step's change: ops, or a contents page or an imported comments file with no ops. */
interface Change {
  readonly ops: readonly Op[];
  readonly contents?: ContentsInsert | undefined;
  readonly imported?: ImportedFile | undefined;
}

/** What each import made of its file, read once the step is made (an import's answer is its summary too). */
const importSummaries = new WeakMap<Change, ImportSummary>();

/** Makes `change` on `model` as one transaction. */
function make(model: Document, change: Change) {
  const { contents, imported } = change;
  if (imported !== undefined) {
    const done = model.importAnnotations(imported.bytes, imported.options);
    importSummaries.set(change, done.summary);
    return done.edited;
  }
  return contents === undefined ? model.apply(change.ops) : model.insertContentsPage(contents.placement, contents.page);
}

/** What a text-capable copy makes after the model: `change`'s ops, its contents page or its imported file. */
function followed(change: Change): EditAction {
  return change.imported === undefined ? (change.contents ?? change.ops) : { imported: change.imported };
}

/**
 * Imports the XFDF or FDF file `bytes` into document `id` as one step named `label`: the
 * document reads it in the extract module, which it moves to first. The result carries the file
 * (`edit.imported`), which a restarted worker imports again.
 *
 * @throws `interchange-malformed`, `interchange-unknown-format`, `interchange-dtd`,
 *   `interchange-too-large`; as `applyEdit`.
 */
export function importComments(
  bytes: Uint8Array,
  options: ImportCommentsOptions,
  id: number,
  signal: AbortSignal,
  label: string,
): Promise<ImportedComments> {
  return serial(current(id), async () => {
    const opened = current(id);
    editable(opened);
    await switchToTextCopy(opened, false);
    const imported: ImportedFile = { bytes, options };
    const change: Change = { ops: [], imported };
    const edit = await apply(change, id, signal, label);
    const summary = importSummaries.get(change);
    if (summary === undefined) throw new Error("the import produced no summary");
    return { edit: { ...edit, imported }, summary };
  });
}

/**
 * Lays out a contents page of document `id`'s bookmarks in `font` and inserts it as one step named
 * `label`. The page is laid out in the text module, which loads for it; the document stays in
 * whichever module it opened in. The result carries the page, which a restarted worker inserts
 * again.
 *
 * @throws `no-bookmarks`, `font-not-embedded`, `missing-glyph`, `invalid-font`; as `applyEdit`.
 */
export function createContentsPage(
  placement: ContentsPlacement,
  font: Uint8Array,
  id: number,
  signal: AbortSignal,
  label = "Create a contents page",
): Promise<EditResult> {
  return serial(current(id), async () => {
    const opened = current(id);
    editable(opened);
    const { model } = opened;
    const listing = await model.ensure(() => model.contentsListing(placement), { signal });
    await loadText();
    const page = layOutContentsPage(listing, { font: Font.fromBytes(font) });
    const contents: ContentsInsert = { placement, page };
    const result = await apply({ ops: [], contents }, id, signal, label);
    return { ...result, contents };
  });
}

/**
 * What a contents page placed as `placement` would list in document `id`, and how many pages it
 * takes laid out in `font` (1 without one).
 */
export async function readContentsListing(
  placement: ContentsPlacement,
  id: number,
  signal: AbortSignal,
  font?: Uint8Array,
): Promise<ContentsPreview> {
  const { model } = current(id);
  const listing = await model.ensure(() => model.contentsListing(placement), { signal });
  if (font === undefined) return { ...listing, pages: 1 };
  await loadText();
  const { boxes } = layOutContentsPage(listing, { font: Font.fromBytes(font) });
  // Six numbers per entry, the second its page on the contents page.
  let pages = 1;
  for (let i = 1; i < boxes.length; i += 6) pages = Math.max(pages, (boxes[i] ?? 0) + 1);
  return { ...listing, pages };
}

async function apply(change: Change, id: number, signal: AbortSignal, label: string): Promise<EditResult> {
  const { ops } = change;
  const opened = current(id);
  editable(opened);
  permitted(opened, needsOf(change));
  alone(ops);
  const { model, edit } = opened;
  const known = await knownOrder(opened, signal);
  const edited = await model.ensure(() => make(model, change), { signal });
  // A protect's passwords open what is drawn from now on, changed or not.
  keepKeys(opened, ops);
  if (!edited.changed) {
    if (asksRewrite(model, edited)) recordRewrite(opened, change, label, Date.now());
    else if (changesProtection(ops)) recordSecurity(opened, change, label, Date.now());
    return { pages: [], history: historyOf(edit.session, false, edit.order), ...sanitisedOf(edited) };
  }
  edit.copy = undefined;
  // The transaction cleared the model's redo stack, whatever happens next.
  clearRedo(edit.session);
  // Pages that only moved draw as they did: nothing to redraw but the new order.
  const shown = onlyMoves(ops) ? [] : edited.touchedPages;
  let after: PagesNow;
  try {
    after = await pagesAfter(model, known, edited.pageOrder, shown.length > 0);
    if (shown.length > 0 || after.moved) await redraw(opened);
  } catch (e) {
    // The edit never reached the screen: take it back out of the model, so the model matches
    // what is drawn. The undone transaction is left on the model's redo stack, but the session
    // has no step for it, so nothing redoes it, and the next edit clears it.
    await revert(model, edit, "undo", e);
    throw e;
  }
  followEdit(opened, followed(change));
  const pages = touched(opened, after, shown);
  const step = record(
    edit.session,
    label,
    pages.length > 0 ? pages : listed(after, edited.touchedPages),
    Date.now(),
    droppedFrom(edit),
  );
  if (after.moved) edit.reorders.set(step.id, onlyMoves(ops));
  const relabels = setsLabels(ops);
  if (relabels) edit.relabels.add(step.id);
  return {
    pages,
    history: historyOf(edit.session, false, edit.order),
    ...(after.moved && after.list !== undefined ? { order: after.list } : {}),
    ...(await relabelled(model, after, relabels)),
    ...madeBy(edited),
  };
}

/** What edit `edited` made and found, for its result: new items, repairs, references, fields. */
function madeBy(edited: ReturnType<typeof make>): Partial<EditResult> {
  return {
    createdOutlineItems: edited.createdOutlineItems,
    createdAnnotations: edited.createdAnnotations,
    ...(edited.createdAttachments === undefined ? {} : { createdAttachments: edited.createdAttachments }),
    outlineRepaired: edited.outlineRepaired,
    ...(edited.references === undefined || edited.references.length === 0 ? {} : { references: edited.references }),
    ...(edited.fields === undefined || edited.fields.length === 0 ? {} : { fields: edited.fields }),
    ...sanitisedOf(edited),
  };
}

/**
 * Whether an edit that changed nothing still asked the next save to rewrite the file: a sanitise
 * that found nothing but earlier versions to remove. It is a step of its own, which undo takes back.
 */
function asksRewrite(model: Document, edited: { readonly sanitised?: SanitiseReport | undefined }): boolean {
  return edited.sanitised !== undefined && model.rewriteRequested();
}

/** The ops that change only the protection the next save writes, which no object holds. */
const SECURITY_OPS: ReadonlySet<string> = new Set(["setEncryption", "removeEncryption"]);

/** Whether `ops` only change the protection: a protect or a removal, a step with no undo entry. */
/**
 * Throws `invalid-op` when `ops` mix a change of protection with other ops: a change of
 * protection is a step of its own, which the model keeps no undo entry for, so an undo of the
 * mixed step would take back the rest and leave the protection (the desktop engine refuses the same).
 */
function alone(ops: readonly Op[]): void {
  if (ops.length < 2 || !ops.some((op) => SECURITY_OPS.has(op.op))) return;
  throw new LaminaPdfError({
    code: "invalid-op",
    kind: "usage",
    message: "a protect or a removal of protection is an edit of its own: apply it without other ops",
    hint: "apply setEncryption or removeEncryption alone, as one step",
    docsUrl: "https://docs.laminapdf.com/reference/codes/invalid-op/",
  });
}

function changesProtection(ops: readonly Op[]): boolean {
  return ops.length > 0 && ops.every((op) => SECURITY_OPS.has(op.op));
}

/** Tells both kinds of barrier step that the depth limit dropped `step`. Pass it to `record`. */
function droppedFrom(edit: EditState) {
  return (step: EditStep): void => {
    edit.rewrites.dropped(step);
    edit.security.dropped(step);
  };
}

/** Records the protect or removal `change` as a step named `label`, with no pages. */
function recordSecurity(opened: Open, change: Change, label: string, time: number): void {
  const { edit } = opened;
  edit.copy = undefined;
  const step = record(edit.session, label, [], time, droppedFrom(edit));
  edit.security.add(step.id, change.ops);
  followEdit(opened, followed(change));
}

/**
 * Undoes or redoes the protect or removal step `id`: redoing applies its ops again; undoing drops
 * the change the next save would make, then makes again the newest such step still done before
 * it, since the model holds one change of protection at a time.
 */
async function moveSecurity(opened: Open, id: number, way: "undo" | "redo"): Promise<void> {
  const { model, edit } = opened;
  const again = async (ops: readonly Op[]) => {
    await model.ensure(() => model.apply(ops));
    followEdit(opened, ops);
  };
  if (way === "redo") {
    await again(edit.security.made(id) ?? []);
    return;
  }
  await settleProtection(opened, id);
}

/**
 * Drops the change of protection the model holds and makes again the newest protection step done
 * (but `except`), or else the newest the depth limit dropped (done for good): what the session's
 * steps say the next save writes.
 */
async function settleProtection(opened: Open, except?: number): Promise<void> {
  const { model, edit } = opened;
  model.cancelEncryption();
  followEdit(opened, { cancelEncryption: true });
  const { steps, position } = edit.session;
  const before = steps
    .slice(0, position)
    .filter((step) => step.id !== except && edit.security.has(step.id))
    .at(-1);
  const ops = before === undefined ? edit.security.floor() : edit.security.made(before.id);
  if (ops === undefined) return;
  await model.ensure(() => model.apply(ops));
  followEdit(opened, ops);
}

/** Undoes or redoes the barrier step `id`, a rewrite-only or a protection step; false for any other step. */
async function moveBarrier(opened: Open, id: number | undefined, way: "undo" | "redo"): Promise<boolean> {
  if (id === undefined) return false;
  if (opened.edit.rewrites.has(id)) await moveRewrite(opened, id, way);
  else if (opened.edit.security.has(id)) await moveSecurity(opened, id, way);
  else return false;
  return true;
}

/** Records the rewrite-only edit `change` as a step named `label`, with no pages. */
function recordRewrite(opened: Open, change: Change, label: string, time: number): void {
  const { edit } = opened;
  edit.copy = undefined;
  // The session forgets its undone steps here, but the model, whose transaction changed nothing,
  // may keep their redo entries: harmless, since no step of the session redoes past this one, and
  // the next edit that changes something clears them.
  const step = record(edit.session, label, [], time, droppedFrom(edit));
  edit.rewrites.add(step.id, change.ops);
  followEdit(opened, followed(change));
}

/**
 * Undoes or redoes the rewrite-only step `id`: redoing applies its ops again (the document is as
 * it was then, so they change nothing and ask for the rewrite again); undoing drops the rewrite,
 * unless another step still asks for it (`RewriteSteps.cancels`).
 */
async function moveRewrite(opened: Open, id: number, way: "undo" | "redo"): Promise<void> {
  const { model, edit } = opened;
  if (way === "redo") {
    const ops = edit.rewrites.made(id) ?? [];
    await model.ensure(() => model.apply(ops));
    followEdit(opened, ops);
    return;
  }
  if (!edit.rewrites.cancels(edit.session, id)) return;
  model.cancelRewrite();
  followEdit(opened, { cancelRewrite: true });
}

/** The step an undo (`way`) or a redo of `session` moves over next. */
function nextStep(session: Session, way: "undo" | "redo"): number | undefined {
  return session.steps[way === "undo" ? session.position - 1 : session.position]?.id;
}

/** What a sanitising edit removed, for its result; nothing for any other edit. */
function sanitisedOf(edited: { readonly sanitised?: SanitiseReport | undefined }): Pick<EditResult, "sanitised"> {
  return edited.sanitised === undefined ? {} : { sanitised: edited.sanitised };
}

/**
 * Undoes or redoes steps of document `id`'s edit session until `position` of them are done, then
 * draws the pages they touched, once. A move that fails half way is taken back, so the document,
 * the history and the pages drawn stay together.
 */
export function goToStep(position: number, id: number, signal: AbortSignal): Promise<EditResult> {
  return serial(current(id), () => moveTo(() => position, id, signal));
}

/**
 * Undoes (`delta` -1) or redoes (+1) one step of document `id`'s edit session, reading where it
 * stands only once the calls before it are done.
 */
export function stepEdit(delta: -1 | 1, id: number, signal: AbortSignal): Promise<EditResult> {
  const opened = current(id);
  return serial(opened, () => moveTo(() => opened.edit.session.position + delta, id, signal));
}

/**
 * Runs `call` after document `opened`'s edit calls before it have settled: the worker serves
 * calls as they come, and an edit's awaits would otherwise let another start against the history
 * it is changing.
 */
export function serial<T>(opened: Open, call: () => Promise<T>): Promise<T> {
  const run = opened.edit.queue.then(call);
  opened.edit.queue = run.catch(() => undefined);
  return run;
}

async function moveTo(position: () => number, id: number, signal: AbortSignal): Promise<EditResult> {
  const opened = current(id);
  editable(opened);
  const { model, edit } = opened;
  const { session } = edit;
  const kept = snapshot(session);
  edit.copy = undefined;
  const done: RevertedStep[] = [];
  const ids = new Set<string>();
  const known = await knownOrder(opened, signal);
  let after: PagesNow;
  try {
    await walkTo(session, position(), (way) => moveOne(opened, way, ids, signal), done);
    // Undo and redo report no page order: the steps that changed the page list say to read it.
    const reordered = done.some((move) => edit.reorders.has(move.step.id));
    const moves = reordered && done.every((move) => edit.reorders.get(move.step.id) === true);
    if (moves) ids.clear();
    after = await pagesAfter(model, known, reordered ? "read" : undefined, ids.size > 0);
    if (ids.size > 0 || after.moved) await redraw(opened);
  } catch (e) {
    await takeBack(opened, kept, done, e);
    throw e;
  }
  const pages = touched(opened, after, [...ids]);
  return {
    pages,
    history: historyOf(session, false, edit.order),
    reverted: done.map((move) => ({ ...move, step: placed(move.step, edit.order) })),
    ...(after.moved && after.list !== undefined ? { order: after.list } : {}),
    ...(await relabelled(
      model,
      after,
      done.some((move) => edit.relabels.has(move.step.id)),
    )),
  };
}

/**
 * Undoes or redoes (`way`) the next step of document `opened`, adding the pages it touched to
 * `ids`, and says whether the model applied or skipped it.
 */
async function moveOne(opened: Open, way: "undo" | "redo", ids: Set<string>, signal: AbortSignal): Promise<Outcome> {
  const { model, edit } = opened;
  if (await moveBarrier(opened, nextStep(edit.session, way), way)) return "applied";
  const reverted = await model.ensure(() => (way === "undo" ? model.undo() : model.redo()), { signal });
  // The model has no entry where the session has a step: they disagree, which only a bug does.
  if (reverted === undefined) throw new Error(`the document has nothing to ${way}`);
  for (const page of reverted.touchedPages) ids.add(page);
  followEdit(opened, way);
  return reverted.outcome;
}

/**
 * Takes back the undos and redos in `done`, newest first, and puts the history back as `kept`
 * was, less the steps the model dropped (a skipped undo or redo leaves it no entry).
 */
async function takeBack(opened: Open, kept: Session, done: readonly RevertedStep[], failure: unknown): Promise<void> {
  const { model, edit } = opened;
  for (const step of [...done].reverse()) {
    if (step.outcome === "skipped") continue;
    const back = step.way === "undo" ? "redo" : "undo";
    if (!(await moveBarrier(opened, step.step.id, back))) {
      await revert(model, edit, back, failure);
      followEdit(opened, back);
    }
  }
  const { session } = edit;
  restore(session, kept);
  for (const step of done) {
    if (step.outcome !== "skipped") continue;
    const index = session.steps.findIndex((s) => s.id === step.step.id);
    if (index >= 0) removeStep(session, index, step.way);
  }
}

/**
 * Applies `steps` to document `id` again, one transaction each, then undoes the newest `undone`
 * of them, and draws once: a restarted worker's document takes back the edits the old one had.
 * The history keeps their labels and times. The source documents the steps copy pages from,
 * `sources`, and the bytes they attach, `blobs`, are added first.
 *
 * @throws an op's error, or a save or reopen error: the document is then marked diverged, since
 *   the edits applied so far can't all be taken back (the depth limit may have dropped some).
 */
export function restoreEdits(
  steps: readonly ReplayedStep[],
  undone: number,
  id: number,
  signal: AbortSignal,
  sources: readonly Uint8Array[] = [],
  blobs: readonly Uint8Array[] = [],
): Promise<EditResult> {
  return serial(current(id), () => replay(steps, undone, id, signal, sources, blobs));
}

async function replay(
  steps: readonly ReplayedStep[],
  undone: number,
  id: number,
  signal: AbortSignal,
  sources: readonly Uint8Array[],
  blobs: readonly Uint8Array[],
): Promise<EditResult> {
  const opened = current(id);
  editable(opened);
  const { model, edit } = opened;
  const ids = new Set<string>();
  edit.copy = undefined;
  let after: PagesNow;
  try {
    for (const source of sources) {
      await model.ensure(() => model.addSource(source), { signal });
      followEdit(opened, { source });
    }
    for (const blob of blobs) {
      model.addBlob(blob);
      followEdit(opened, { blob });
    }
    const known = await knownOrder(opened, signal);
    let order = known;
    for (const step of steps) order = await replayStep(opened, step, order, ids, signal);
    for (let i = 0; i < undone && edit.session.position > 0; i++) {
      if (await moveBarrier(opened, nextStep(edit.session, "undo"), "undo")) {
        stepBack(edit.session, "applied");
        continue;
      }
      const reverted = await model.ensure(() => model.undo(), { signal });
      if (reverted === undefined) break;
      stepBack(edit.session, reverted.outcome);
      followEdit(opened, "undo");
    }
    after = await pagesAfter(model, known, "read", true);
    if (ids.size > 0 || after.moved) await redraw(opened);
  } catch (e) {
    edit.diverged = true;
    throw diverged(e);
  }
  // The file reopened as it was: the saved document is the one opened.
  edit.session.saved = 0;
  return {
    pages: touched(opened, after, [...ids]),
    history: historyOf(edit.session, false, edit.order),
    ...(after.moved && after.list !== undefined ? { order: after.list } : {}),
    ...(await relabelled(
      model,
      after,
      steps.some((step) => setsLabels(step.ops)),
    )),
  };
}

/**
 * Applies one replayed step and records it, adding the pages to draw again to `ids`; returns the
 * page order after it (`order` before it).
 */
async function replayStep(
  opened: Open,
  step: ReplayedStep,
  order: PageOrder,
  ids: Set<string>,
  signal: AbortSignal,
): Promise<PageOrder> {
  const { model, edit } = opened;
  // The reopened file counts as opened with the password it opened with again, not a
  // permissions password given before the restart (the page keeps none): a step its limits
  // forbid fails the replay, and the edits are reported lost, as the desktop does.
  permitted(opened, needsOf(step));
  const edited = await model.ensure(() => make(model, step), { signal });
  if (!edited.changed) {
    if (asksRewrite(model, edited)) recordRewrite(opened, step, step.label, step.at);
    return order;
  }
  const moves = onlyMoves(step.ops);
  if (!moves) for (const page of edited.touchedPages) ids.add(page);
  followEdit(opened, followed(step));
  const pages = await model.ensure(() => model.pages);
  const wanted = new Set(edited.touchedPages);
  const recorded = record(
    edit.session,
    step.label,
    pages.filter((page) => wanted.has(page.id)),
    step.at,
    droppedFrom(edit),
  );
  if (setsLabels(step.ops)) edit.relabels.add(recorded.id);
  if (samePages(pages, order)) return order;
  edit.reorders.set(recorded.id, moves);
  return orderOf(pages.map((page) => page.id));
}

/**
 * The ops that change page labels without changing the page list (those that change it report
 * the new order, labels included): every page's label may change, none of its pixels.
 */
const LABEL_OPS: ReadonlySet<string> = new Set(["setPageLabels"]);

/** Whether `ops` change the page labels as `LABEL_OPS` do. */
function setsLabels(ops: readonly Op[]): boolean {
  return ops.some((op) => LABEL_OPS.has(op.op));
}

/**
 * Every page with its label now, as `relabelled`, when the call changed the labels (`relabels`)
 * but not the page list, whose new order already carries them; nothing otherwise. The edit is
 * already made and recorded, so this read never fails the call: it ignores the caller's abort,
 * and a page list it can't read leaves the labels as the page last knew them.
 */
async function relabelled(
  model: Document,
  after: PagesNow,
  relabels: boolean,
): Promise<{ relabelled?: readonly PageInfo[] }> {
  if (!relabels || after.moved) return {};
  try {
    return { relabelled: after.list ?? (await model.ensure(() => model.pages)) };
  } catch {
    return {};
  }
}

/** A label for an edit whose caller gave none: its ops' names. */
function describe(ops: readonly Op[]): string {
  return ops.map((op) => op.op).join(", ");
}

/** Ops that only move pages: the moved pages draw as they did, so nothing is drawn again. */
const MOVE_OPS: ReadonlySet<string> = new Set(["movePages", "reversePages"]);

/** Whether every op of `ops` only moves pages. */
function onlyMoves(ops: readonly Op[]): boolean {
  return ops.length > 0 && ops.every((op) => MOVE_OPS.has(op.op));
}

/** The pages after an edit, undo or redo: read when needed, and whether the page list changed. */
interface PagesNow {
  /** Every page now, when it was read: when the list changed, or pages are to be drawn again. */
  readonly list: readonly PageInfo[] | undefined;
  readonly moved: boolean;
}

/**
 * Where each page of document `opened` is: kept after each call that read the pages, and read once
 * the first time an edit needs it.
 */
async function knownOrder(opened: Open, signal: AbortSignal): Promise<PageOrder> {
  const { model, edit } = opened;
  if (edit.order === undefined) {
    const pages = await model.ensure(() => model.pages, { signal });
    edit.order = orderOf(pages.map((page) => page.id));
  }
  return edit.order;
}

/**
 * The pages after an edit, undo or redo, from what it says it did: `reported` is the page order an
 * edit reports (the façade's `Edited::page_order`), `"read"` for an undo or redo of a step that
 * changed the page list, and undefined when it changed none. The pages are read when the list may
 * have changed or `drawn` pages need their sizes. An edit must leave the pages in the order it
 * reports, and one that reports none must keep their count: the view follows the pages by what the
 * edit says it did, and would otherwise show some pages in another's place.
 */
async function pagesAfter(
  model: Document,
  known: PageOrder,
  reported: readonly string[] | "read" | undefined,
  drawn: boolean,
): Promise<PagesNow> {
  if (reported === undefined) {
    const count = await model.ensure(() => model.pageCount);
    if (count !== known.size) throw new Error("the edit changed the page list without reporting its order");
    return { list: drawn ? await model.ensure(() => model.pages) : undefined, moved: false };
  }
  const list = await model.ensure(() => model.pages);
  if (reported !== "read" && (list.length !== reported.length || list.some((page, i) => page.id !== reported[i]))) {
    throw new Error("the edit left the pages in another order than it reported");
  }
  return { list, moved: !samePages(list, known) };
}

/** Whether `pages` are the pages of `order`, in its order. */
function samePages(pages: readonly PageInfo[], order: PageOrder): boolean {
  return pages.length === order.size && pages.every((page, i) => order.get(page.id) === i);
}

/** The pages with these IDs, by ID and index, from the pages read after the edit (none when it read none). */
function listed(after: PagesNow, ids: readonly string[]): PageInfo[] {
  const wanted = new Set(ids);
  return (after.list ?? []).filter((page) => wanted.has(page.id));
}

/**
 * Undoes (or redoes) the transaction just applied (or undone); when that fails too, marks the
 * document diverged.
 */
async function revert(model: Document, edit: EditState, way: "undo" | "redo", failure: unknown): Promise<void> {
  let reverted: Reverted | undefined;
  try {
    reverted = await model.ensure(() => (way === "undo" ? model.undo() : model.redo()));
  } catch (e) {
    edit.diverged = true;
    throw diverged([failure, e]);
  }
  // A partial outcome still restored what it could; only nothing at all leaves them apart.
  if (reverted === undefined || reverted.outcome === "skipped") {
    edit.diverged = true;
    throw diverged(failure);
  }
}

/**
 * The pages with these IDs among `after`, in index order. What the worker kept of them is
 * forgotten: of every page when the page list changed, since it is kept by index. The edit session
 * names its steps' pages from `after` from now on.
 */
function touched(opened: Open, after: PagesNow, ids: readonly string[]): PageInfo[] {
  const { edit } = opened;
  if (after.moved && after.list !== undefined) edit.order = orderOf(after.list.map((page) => page.id));
  const pages = listed(after, ids);
  const indices = after.moved ? undefined : pages.map((page) => page.index);
  forgetText(indices);
  forgetSearch(indices);
  forgetLinks(indices);
  forgetAnnotations(indices);
  forgetForm();
  forgetSummary();
  return pages;
}

/**
 * Writes a copy of the model's changes since the last save and swaps in a render document opened
 * from the saved file with it. The old one keeps drawing until the new one is open, and is closed
 * after. The copy is only drawn (`drawCopy`), so it skips what only a saved file needs. It is never
 * refused for a signature an edit breaks: the pages must show the edit, and only a save asks
 * before it breaks one.
 */
async function redraw(opened: Open): Promise<void> {
  const { model, edit } = opened;
  // Only the appended revision, unless the saved file must be rewritten (a repaired one).
  const { bytes, report } = await model.ensure(() => model.drawCopy({ mode: "auto", output: "appendedOnly" }));
  edit.drawn = { bytes, whole: report.mode === "fullRewrite" };
  await reopen(opened);
}

/** Swaps in a render document opened from the saved file and the copy drawn after it. */
async function reopen(opened: Open): Promise<void> {
  const { edit } = opened;
  const { drawn } = edit;
  const source =
    drawn === undefined
      ? edit.source
      : drawn.whole
        ? bytesSource(drawn.bytes)
        : joined([edit.source, bytesSource(drawn.bytes)]);
  const options = edit.renderLimits === undefined ? {} : { limits: edit.renderLimits };
  // Not the caller's signal: the model has moved on, so the reopen finishes either way.
  const next = await filling(
    opened.remote,
    () => openWithKeys(source, options, opened.keys),
    new AbortController().signal,
  );
  const old = opened.render;
  opened.render = next;
  old.close();
}

/**
 * What saving document `id` with `ops` applied would break, before they apply: the signature
 * restrictions each op violates, in order, so the reader can ask first (E2 plan §6).
 */
export function wouldViolate(ops: readonly Op[], id: number, signal: AbortSignal): Promise<Violation[]> {
  const opened = current(id);
  return serial(opened, () =>
    opened.model.ensure(() => ops.flatMap((op) => opened.model.wouldViolate(op)), { signal }),
  );
}

/**
 * What a sanitise of `categories` would remove from document `id`, with nothing removed (no step,
 * no change). Hidden content needs the model to be a text-capable copy (`editInTextCopy`).
 */
export function previewSanitise(
  categories: readonly SanitiseCategory[],
  id: number,
  signal: AbortSignal,
): Promise<SanitiseReport> {
  const opened = current(id);
  return serial(opened, () => {
    editable(opened);
    return opened.model.ensure(() => opened.model.previewSanitise(categories), { signal });
  });
}

/** How saving document `id` with `options` would go: its constraint, signatures, mode and warnings. */
export function planSave(options: SaveOptions, id: number, signal: AbortSignal): Promise<PlannedSave> {
  const opened = current(id);
  return serial(opened, () => opened.model.ensure(() => opened.model.plan(options), { signal }));
}

/**
 * Document `id`'s metadata as its edits leave it (Info and XMP read together), for the properties
 * dialog's form. Read from the edited document, never the text copy, which takes the edits only once it has
 * replayed them.
 */
export function readMetadata(id: number, signal: AbortSignal): Promise<DocumentMetadata> {
  const opened = current(id);
  return serial(opened, () => opened.model.ensure(() => opened.model.metadata(), { signal }));
}

/** Document `id`'s XMP metadata as text, as its edits leave it, for the properties dialog's XMP tab. */
export function readXmpPacket(id: number, signal: AbortSignal): Promise<XmpText> {
  const opened = current(id);
  return serial(opened, () => opened.model.ensure(() => opened.model.xmpPacket(), { signal }));
}

/**
 * Page `index` of document `id`'s boxes in user space, as its edits leave them, for the page-setup
 * dialogs: read from its text-capable copy, which the extract module opened and which makes every
 * edit the model made (the model may be open in the base module, which can't read them).
 */
export function readPageBoxes(index: number, id: number, signal: AbortSignal): Promise<PageBoxesRead> {
  return serial(current(id), async () => {
    const model = await textModel(signal);
    return model.ensure(() => model.pageBoxes(index), { signal });
  });
}

/** The objects Lamina PDF added to page `index` of document `id`, as its edits leave them (they work in every module, so the edit model reads them). */
export function readAddedObjects(index: number, id: number, signal: AbortSignal): Promise<AddedObject[]> {
  const opened = current(id);
  return serial(opened, () => opened.model.ensure(() => opened.model.content.added(index), { signal }));
}

/** Every page's page marks of document `id`, as its edits leave them (they work in every module, so the edit model reads them). */
export function readPageMarks(id: number, signal: AbortSignal): Promise<PageMarkInfo[][]> {
  const opened = current(id);
  return serial(opened, () =>
    opened.model.ensure(
      () => Array.from({ length: opened.model.pageCount }, (_, index) => opened.model.content.pageMarks(index)),
      { signal },
    ),
  );
}

/** The picture the page mark `mark` on page `index` of document `id` shows, as the file it was made from. */
export function readPageMarkPicture(
  index: number,
  mark: string,
  id: number,
  signal: AbortSignal,
): Promise<Uint8Array | undefined> {
  const opened = current(id);
  return serial(opened, () => opened.model.ensure(() => opened.model.content.pageMarkPicture(index, mark), { signal }));
}

/** The text runs of page `index` of document `id`, as its edits leave them, read from its text-capable copy as `readPageBoxes` is. */
export function readTextRuns(index: number, id: number, signal: AbortSignal): Promise<ContentTextRun[]> {
  return serial(current(id), async () => {
    const model = await textModel(signal);
    return model.ensure(() => model.content.textRuns(index), { signal });
  });
}

/** The objects page `index` of document `id` draws, as its edits leave them, read from its text-capable copy as `readPageBoxes` is. */
export function readContentObjects(index: number, id: number, signal: AbortSignal): Promise<PageObject[]> {
  return serial(current(id), async () => {
    const model = await textModel(signal);
    return model.ensure(() => model.content.objects(index), { signal });
  });
}

/** The points and the paint of the path `object` on page `index` of document `id`, as its edits leave them; read as `readContentObjects` reads. */
export function readPathDetails(
  index: number,
  object: ObjectRef,
  id: number,
  signal: AbortSignal,
): Promise<PathDetails> {
  return serial(current(id), async () => {
    const model = await textModel(signal);
    return model.ensure(() => model.content.pathDetails(index, object), { signal });
  });
}

/** What `editText` would do on page `index` of document `id`, without doing it; read as `readTextRuns` reads. */
export function planEditText(
  index: number,
  run: TextRunRef,
  text: string,
  fonts: AnnotFont[] | undefined,
  id: number,
  signal: AbortSignal,
): Promise<TextEditReport> {
  return serial(current(id), async () => {
    const model = await textModel(signal);
    return model.ensure(() => model.content.planEditText(index, run, text, fonts), { signal });
  });
}

/** What each match of a `replaceText` of document `id` would do, without doing it; read as `readTextRuns` reads. */
export function planReplaceText(
  edits: TextReplacement[],
  fonts: AnnotFont[] | undefined,
  id: number,
  signal: AbortSignal,
): Promise<ReplacementPlan[]> {
  return serial(current(id), async () => {
    const model = await textModel(signal);
    return model.ensure(() => model.content.planReplaceText(edits, fonts), { signal });
  });
}

/** Document `id`'s page label ranges, as its edits leave them, for the labels editor; read as `readPageBoxes` reads. */
export function readLabelRanges(id: number, signal: AbortSignal): Promise<PageLabelRange[]> {
  return serial(current(id), async () => {
    const model = await textModel(signal);
    return model.ensure(() => model.labelRanges(), { signal });
  });
}

/** The token of the next copy a save writes. */
let nextCopy = 1;

/**
 * Writes document `id` as a save with `options` would, for the page to write where the file
 * lives; the document stays unsaved until `adoptEdits` takes the copy. `whole` copies are the
 * file a save writes; Save a copy writes one too and never adopts it.
 *
 * @throws the save's refusals (`would-invalidate-signatures`, `requires-rewrite`, …); a diverged
 *   or encrypted document's.
 */
export function copyEdits(options: SaveOptions, id: number, signal: AbortSignal): Promise<SavedCopy> {
  const opened = current(id);
  return serial(opened, async () => {
    editable(opened);
    const { model, edit } = opened;
    const { bytes, report } = await model.ensure(() => model.saveCopy({ ...options, output: "whole" }), { signal });
    const token = nextCopy++;
    edit.copy = { token, bytes, historyCleared: report.historyCleared };
    return { token, bytes, report };
  });
}

/**
 * Writes document `id` as a save with `options` would with `ops` applied, and leaves the document
 * as it was (Save a copy of a change a signature refused). The ops apply to the model, the copy is
 * written and the ops are undone in one go, so nothing draws them and the history records no step.
 * The transaction clears the model's redo stack, so the steps undone go from the history too.
 *
 * @throws the ops' error or the save's refusal, with the document unchanged; diverged when the
 *   undo couldn't take the ops back.
 */
export function copyWithEdit(
  ops: readonly Op[],
  options: SaveOptions,
  id: number,
  signal: AbortSignal,
): Promise<EditedCopy> {
  const opened = current(id);
  return serial(opened, async () => {
    editable(opened);
    permitted(
      opened,
      ops.flatMap((op) => needsFor(op)),
    );
    const { model, edit } = opened;
    // One call: no abort can land between the ops and their undo. As in `apply`, the transaction
    // clears the model's redo stack, so the session's undone steps go too (below), and the undone
    // copy transaction is left on the model's redo stack, where no step of the session names it:
    // nothing redoes it, and the next edit clears it.
    // A protect or a removal changes no object, so there is no transaction to undo: the change
    // of protection the copy was written with is dropped instead (`settleProtection`).
    const protects = ops.some((op) => SECURITY_OPS.has(op.op));
    const copied = await model.ensure(
      () => {
        const changed = model.apply(ops).changed;
        if (!changed && !protects) return undefined;
        let written: { readonly bytes: Uint8Array; readonly report: SaveReport } | undefined;
        let failure: unknown;
        try {
          written = model.saveCopy({ ...options, output: "whole" });
        } catch (e) {
          failure = e;
        }
        const reverted = changed ? model.undo() : undefined;
        return { written, failure, reverted, changed };
      },
      { signal },
    );
    if (protects) await settleProtection(opened);
    if (copied === undefined) throw new Error("the change changes nothing: there is nothing to copy");
    edit.copy = undefined;
    const { reverted } = copied;
    if (copied.changed) {
      clearRedo(edit.session);
      if (reverted === undefined || reverted.outcome !== "applied") {
        edit.diverged = true;
        throw diverged(copied.failure);
      }
    }
    if (copied.written === undefined) throw copied.failure;
    return { ...copied.written, history: historyOf(edit.session, false, edit.order) };
  });
}

/**
 * Makes the copy `token` names document `id`'s saved file, once the page has written it where
 * the file lives: the model rebases onto it, the pages are drawn from it, and the history marks
 * this point saved (or empties, when the save couldn't keep it).
 *
 * @throws when an edit, undo or redo since the copy made it stale: the copy written isn't the
 *   document any more, which stays unsaved.
 */
export function adoptEdits(token: number, id: number): Promise<EditHistory> {
  const opened = current(id);
  return serial(opened, async () => {
    const { model, edit } = opened;
    const { copy } = edit;
    if (copy?.token !== token) throw new Error("the document changed after this copy was written: it stays unsaved");
    edit.copy = undefined;
    await model.ensure(() => model.adoptCopy(copy.bytes, copy.historyCleared));
    followEdit(opened, { adopted: copy.bytes, historyCleared: copy.historyCleared });
    rebaseReopen(opened, copy.bytes, copy.historyCleared);
    edit.source = bytesSource(copy.bytes);
    savedSources.add(edit.source);
    edit.drawn = undefined;
    if (copy.historyCleared) {
      clearHistory(edit.session);
      edit.rewrites.clear();
      edit.security.clear();
    } else markSaved(edit.session);
    await reopen(opened);
    return historyOf(edit.session, false, edit.order);
  });
}

/**
 * The render document of `source`: opened without a password, else with each of `keys` in turn.
 * The copy drawn after a protect is encrypted under the passwords it set; one after a removal
 * under none; the rest under the file's own.
 */
function openWithKeys(source: RenderSource, options: RenderOpenOptions, keys: readonly string[]): RenderDocument {
  const backend = currentBackend();
  try {
    return backend.open(source, options);
  } catch (e) {
    if (!isRenderError(e) || (e.code !== "password-required" && e.code !== "wrong-password")) throw e;
    for (const password of keys) {
      try {
        return backend.open(source, { ...options, password });
      } catch (failed) {
        if (!isRenderError(failed) || failed.code !== "wrong-password") throw failed;
      }
    }
    throw e;
  }
}

function bytesSource(bytes: Uint8Array): RenderSource {
  return { size: bytes.length, readSync: (offset, length) => bytes.subarray(offset, offset + length) };
}

/** The files saves wrote, in memory: reading one back copies nothing. */
const savedSources = new WeakSet<RenderSource>();

/** Whether `source` is a file a save wrote (in memory), not the file opened. */
export function isSavedSource(source: RenderSource): boolean {
  return savedSources.has(source);
}

/**
 * `parts` one after another, read in place: the file and the revisions appended to it, never
 * copied into one buffer. A part that answers `undefined` (a remote file's bytes not fetched yet)
 * makes the read answer `undefined`, which `filling` fetches.
 */
function joined(parts: readonly RenderSource[]): RenderSource {
  const starts: number[] = [];
  let size = 0;
  for (const part of parts) {
    starts.push(size);
    size += part.size;
  }
  return {
    size,
    readSync(offset, length) {
      const end = Math.min(size, offset + length);
      const pieces: Uint8Array[] = [];
      for (let i = 0; i < parts.length; i++) {
        const start = starts[i] as number;
        const part = parts[i] as RenderSource;
        const from = Math.max(offset, start);
        const to = Math.min(end, start + part.size);
        if (from >= to) continue;
        const piece = part.readSync(from - start, to - from);
        if (piece === undefined) return undefined;
        pieces.push(piece);
      }
      return pieces.length === 1 ? pieces[0] : concat(pieces);
    },
  };
}

function concat(pieces: readonly Uint8Array[]): Uint8Array {
  const out = new Uint8Array(pieces.reduce((sum, piece) => sum + piece.length, 0));
  let at = 0;
  for (const piece of pieces) {
    out.set(piece, at);
    at += piece.length;
  }
  return out;
}
