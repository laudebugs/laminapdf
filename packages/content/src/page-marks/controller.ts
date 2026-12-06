// The Page marks dialog's state over one open document (Paper A03): which dialog is open and on what,
// the marks Manage page marks lists, and each tab's primary button as one op and one undo step. The
// dialog asks; this reads the pages' pictures and text, finds the fonts, makes the ops and says
// what happened. Nothing here reads a clock but the ops' dates.

import { pickedFile } from "@laminapdf/comment/picked-file";
import type { PageMarkInfo } from "@laminapdf/sdk";
import type { Platform, ToastQueue } from "@laminapdf/ui";
import { formatBytes } from "@laminapdf/ui";
import type { SignatureRestriction } from "@laminapdf/ui/editing";
import {
  laterMessage,
  type ManagedMark,
  type MarkChoice,
  type MarkFont,
  type MarkImage,
  type MarkStart,
  type MarkTab,
  type PageText,
  textOfTab,
  whereOf,
} from "@laminapdf/ui/editing";
import type { Viewer } from "@laminapdf/viewer";
import type { ContentController } from "../controller.ts";
import { fallbackChain } from "../fonts/fallback.ts";
import type { ContentEngine } from "../host.ts";
import { type ReadImage, readImage } from "../images.ts";
import { cssFamily } from "../text-look.ts";
import { editOf, groupMarks, kindOf, type MarkGroup, managedOf } from "./groups.ts";
import {
  addMarkOp,
  batesSpec,
  deleteMarkOp,
  headerFooterSpec,
  type MarkSpec,
  newMarkId,
  updateMarkOp,
  watermarkSpec,
} from "./ops.ts";

/** The dialog open on a mark: what it shows, and what the file says of saving it. */
export interface OpenMarks {
  /** Which opening this is: the probe replaces the object, but not this, so a change keys on it. */
  readonly opening: number;
  readonly start: MarkStart;
  /** The mark being edited. */
  readonly id: string | undefined;
  /** The restrictions of a signature the mark would break; none for a file that saves plainly. */
  readonly signed: readonly SignatureRestriction[];
  /** False on a PDF/A-1 file, which can't hold an optional content group, and until the file has been asked. */
  readonly canHide: boolean;
  /** Today, as the dialog opened: what the date formats' examples and `[Date]` show. */
  readonly today: Date;
}

/** What the controller shows. */
export interface PageMarksState {
  readonly dialog: OpenMarks | undefined;
  /** Manage page marks: its marks, or why it has none to show yet; undefined while closed. */
  readonly manage: readonly ManagedMark[] | "reading" | "failed" | undefined;
  /** The mark being added: how far along when that is known. */
  readonly working: { readonly value?: number } | undefined;
}

/** What the controller needs of the app. */
export interface PageMarksHost {
  readonly platform: Platform;
  readonly toasts: ToastQueue;
}

/** The code of `error`, "" when it has none. */
function reasonOf(error: unknown): string {
  return error instanceof Error ? error.message : String(error);
}

/** Page marks over one open document. */
export class PageMarksController {
  readonly #engine: ContentEngine;
  readonly #viewer: Viewer;
  readonly #content: ContentController;
  readonly #host: PageMarksHost;
  readonly #listeners = new Set<() => void>();
  /** The pictures chosen for a watermark in this session, by their object URL, and the blobs that hold their bytes. */
  readonly #pictures = new Map<string, { readonly blob: string; readonly image: MarkImage }>();
  #groups: readonly MarkGroup[] = [];
  #reading = 0;
  #openings = 0;
  #editing = 0;
  #disposed = false;
  #stopHistory: () => void = () => undefined;
  #state: PageMarksState = { dialog: undefined, manage: undefined, working: undefined };

  constructor(engine: ContentEngine, viewer: Viewer, content: ContentController, host: PageMarksHost) {
    this.#engine = engine;
    this.#viewer = viewer;
    this.#content = content;
    this.#host = host;
    // Undo and redo change what Manage page marks lists: read it again while it is open.
    let position = viewer.edits.getState().history.position;
    this.#stopHistory = viewer.edits.subscribe(() => {
      const now = viewer.edits.getState().history.position;
      if (now === position) return;
      position = now;
      if (this.#state.manage !== undefined) void this.#readMarks(false);
    });
  }

  /** Lets go of what the controller holds: the history listener and the pictures' URLs. A change still in flight ends silently. */
  dispose(): void {
    this.#disposed = true;
    this.#stopHistory();
    for (const { image } of this.#pictures.values()) URL.revokeObjectURL(image.url);
    this.#pictures.clear();
    this.#listeners.clear();
  }

  getState = (): PageMarksState => this.#state;

  subscribe = (listener: () => void): (() => void) => {
    this.#listeners.add(listener);
    return () => this.#listeners.delete(listener);
  };

  #set(change: Partial<PageMarksState>): void {
    this.#state = { ...this.#state, ...change };
    for (const listener of [...this.#listeners]) listener();
  }

  // What the dialog reads.

  /** Each page's label, in page order. */
  labels(): readonly string[] {
    return this.#engine.getState().pages.map((page, i) => page.label ?? String(i + 1));
  }

  /** The open document's name, which `[File name]` stands for. */
  fileName(): string {
    return this.#engine.getState().fileName;
  }

  /** Page `page`'s size in points. */
  sizeOf(page: number) {
    return this.#content.sizeOf(page) ?? { width: 612, height: 792 };
  }

  /** The fonts the selects offer, naming what a bundled font's download costs. */
  fonts(): readonly MarkFont[] {
    const registry = this.#content.registry;
    return registry.selectable().map((font) => {
      const pending = registry.toFetch([font.id]).length > 0;
      const costly = pending && font.bytes !== undefined && font.bytes > 100_000;
      const note = costly ? ` · ${laterMessage("content.font.download", { size: formatBytes(font.bytes ?? 0) })}` : "";
      return { id: font.id, label: `${font.family}${note}` };
    });
  }

  /** The characters of `text` no font would draw when it is set in `fontId`. */
  lacks(fontId: string, text: string): readonly string[] {
    return fallbackChain(this.#content.fonts(), fontId, text).missing;
  }

  /** The browser's font stack for `fontId`. */
  css = (fontId: string): string => cssFamily(fontId);

  /** Page `page` drawn as it is now, as wide as the preview needs at twice its pixels. */
  async picture(page: number): Promise<CanvasImageSource | undefined> {
    const size = this.sizeOf(page);
    const scale = Math.min(2, 560 / Math.max(size.width, 1));
    const drawn = await this.#engine.thumbnail(page, scale, new AbortController().signal);
    return drawn.bitmap;
  }

  /** The text page `page` shows now, with its boxes. */
  async existing(page: number): Promise<readonly PageText[]> {
    const runs = await this.#engine.textRuns(page);
    return runs.map((run) => ({ text: run.text, bounds: run.bounds as PageText["bounds"] }));
  }

  /** Asks for a JPEG or PNG for a watermark and adds its bytes to the document. */
  async pickImage(): Promise<MarkImage | undefined> {
    const [picked] = await this.#host.platform.openFiles({ multiple: false, accept: "images" });
    if (picked === undefined) return undefined;
    const file = await pickedFile(picked);
    const image = await readImage(file);
    if (this.#disposed) return undefined;
    if (image === undefined) {
      this.#host.toasts.add({ message: laterMessage("content.unsupported.body", { file: file.name }) });
      return undefined;
    }
    return this.#remember(image);
  }

  /** Keeps `image` for the dialog: an object URL to show it and the blob that holds its bytes in the document. */
  async #remember(image: ReadImage): Promise<MarkImage | undefined> {
    const url = URL.createObjectURL(new Blob([new Uint8Array(image.bytes)], { type: image.type }));
    const shown = { name: image.name, url, width: image.width, height: image.height };
    const blob = await this.#engine.addBlob(image.bytes);
    if (this.#disposed) {
      URL.revokeObjectURL(url);
      return undefined;
    }
    this.#pictures.set(url, { blob, image: shown });
    return shown;
  }

  /**
   * Gives back the picture of the watermark or background `group` when this session doesn't have it, from the file's
   * own copy (a reopened file has none in the session): the bytes go back in the document under the ID the mark
   * names, so an update that keeps the picture finds it. Where the engine can't read it, the dialog asks again.
   */
  async #recoverPicture(group: MarkGroup): Promise<void> {
    const read = this.#engine.pageMarkPicture;
    const [kind, spec] = Object.entries(group.first)[0] as [string, { mark?: { image?: { blob: string } } }];
    const blob = spec.mark?.image?.blob;
    const page = group.pages[0];
    if (read === undefined || blob === undefined || page === undefined) return;
    if ((kind !== "watermark" && kind !== "background") || this.#imageOf(blob) !== undefined) return;
    try {
      const bytes = await read.call(this.#engine, page, group.id);
      if (bytes === undefined || this.#disposed) return;
      const image = await readImage({
        name: laterMessage("pagemarks.manage.picture"),
        arrayBuffer: async () => bytes.slice().buffer,
      });
      if (image !== undefined) await this.#remember(image);
    } catch (error) {
      console.error("Reading the picture of a page mark failed", error);
    }
  }

  // Opening and closing.

  /** Opens the dialog to add a mark on `tab`. */
  openAdd(tab: MarkTab): void {
    this.#open({
      opening: ++this.#openings,
      start: { mode: "add", tab },
      id: undefined,
      signed: [],
      canHide: false,
      today: new Date(),
    });
  }

  #open(dialog: OpenMarks): void {
    this.#set({ dialog, manage: undefined, working: undefined });
    void this.#probe(dialog);
  }

  /** Reads what the file says of saving a mark: a signature it would break, and whether it holds optional content. */
  async #probe(dialog: OpenMarks): Promise<void> {
    const first = this.#engine.getState().pages[0]?.id;
    // Each answer is an extra, read on its own so one failing keeps the other: without the
    // signatures the dialog warns of none; without the claims it leaves out the one choice (a layer
    // a reader can hide) that a PDF/A-1 file would refuse.
    const [violations, metadata] = await Promise.allSettled([
      first === undefined ? [] : this.#engine.wouldViolate([probeOp(first)]),
      this.#engine.conformance(),
    ]);
    const signed = (violations.status === "fulfilled" ? violations.value : []).map((v) => ({
      restriction: v.restriction as SignatureRestriction["restriction"],
      ...(v.permission === undefined ? {} : { permission: v.permission }),
      ...(v.signature.revision === undefined ? {} : { revision: v.signature.revision }),
    }));
    const canHide = metadata.status === "fulfilled" && !(metadata.value.pdfa ?? "").startsWith("1");
    if (this.#state.dialog?.opening === dialog.opening && !this.#disposed) {
      this.#set({ dialog: { ...dialog, signed, canHide } });
    }
  }

  /** Closes the dialog and Manage page marks. The pictures chosen stay, so a mark that holds one can be edited again in this session. */
  close(): void {
    this.#set({ dialog: undefined, manage: undefined, working: undefined });
  }

  /** Opens Manage page marks, reading the marks the file holds. */
  async openManage(): Promise<void> {
    this.#set({ dialog: undefined, manage: "reading" });
    await this.#readMarks(true);
  }

  /** Reads the marks; only the newest read counts, and one that finds Manage page marks closed is dropped. */
  async #readMarks(first: boolean): Promise<void> {
    const mine = ++this.#reading;
    const current = () => mine === this.#reading && !this.#disposed && this.#state.manage !== undefined;
    try {
      const marks: PageMarkInfo[][] = await this.#engine.pageMarks();
      if (!current()) return;
      this.#groups = groupMarks(marks);
      const labels = this.labels();
      this.#set({ manage: this.#groups.map((g) => managedOf(g, labels)) });
    } catch (error) {
      console.error("Reading the page marks failed", error);
      if (current() && first) this.#set({ manage: "failed" });
    }
  }

  /** Opens the dialog on the mark `id` that Manage page marks listed. */
  async edit(id: string): Promise<void> {
    const group = this.#groups.find((g) => g.id === id);
    if (group === undefined) return;
    // Reading the picture takes a round trip: only the newest Edit opens its dialog, and not over Manage page marks closed meanwhile.
    const mine = ++this.#editing;
    await this.#recoverPicture(group);
    if (this.#disposed || mine !== this.#editing || this.#state.manage === undefined) return;
    const fonts = this.#content.documentFonts;
    const edit = editOf(group, {
      fontIdOf: (name) => fonts.idOf(name),
      imageOf: (blob) => this.#imageOf(blob),
    });
    this.#open({
      opening: ++this.#openings,
      start: { mode: "edit", edit },
      id,
      signed: [],
      canHide: false,
      today: new Date(),
    });
  }

  /** The picture chosen in this session that `blob` names. */
  #imageOf(blob: string): MarkImage | undefined {
    return [...this.#pictures.values()].find((picture) => picture.blob === blob)?.image;
  }

  // Making the ops.

  /** The font names for `text` set in `fontId`, fetching and adding what the document doesn't have. */
  async #fontsFor(fontId: string, text: string): Promise<readonly string[] | undefined> {
    const plan = await this.#content.documentFonts.forText(fontId, text);
    if (plan.missing.length > 0) {
      this.#host.toasts.add({ message: laterMessage("content.font.missing", { characters: plan.missing.join(" ") }) });
      return undefined;
    }
    return plan.fonts;
  }

  /** The mark `choice` makes, with the fonts it needs. */
  async #specOf(choice: MarkChoice): Promise<MarkSpec | undefined> {
    const date = choice.tab === "headerFooter" ? choice.date : "";
    const fonts = await this.#fontsFor(
      choice.values.fontId,
      textOfTab(choice.tab, choice.values, date, this.fileName()),
    );
    if (fonts === undefined) return undefined;
    if (choice.tab === "bates") return batesSpec(choice.values, fonts);
    if (choice.tab === "headerFooter") return headerFooterSpec(choice.values, fonts, choice.date, this.fileName());
    const blob = choice.image === undefined ? undefined : this.#pictures.get(choice.image.url)?.blob;
    return watermarkSpec(choice.values, choice.values.source === "image" ? [] : fonts, blob);
  }

  /** Adds the mark `choice` names, or updates the one being edited, as one undo step. */
  async apply(choice: MarkChoice): Promise<void> {
    const open = this.#state.dialog;
    if (open === undefined) return;
    this.#set({ working: {} });
    try {
      const mark = await this.#specOf(choice);
      if (mark !== undefined) await this.#make(choice, mark, open);
    } catch (error) {
      if (!this.#disposed) {
        this.#host.toasts.add({ message: laterMessage("pagemarks.failed", { reason: reasonOf(error) }) });
      }
    }
    if (this.#state.dialog?.opening === open.opening) this.#set({ working: undefined });
  }

  /** Makes the op; the dialog closes with it unless the person closed it (or opened another) while it ran. */
  async #make(choice: MarkChoice, mark: MarkSpec, open: OpenMarks): Promise<void> {
    const pages = choice.pages.map((i) => this.#content.pageIdOf(i));
    const kind = laterMessage(`pagemarks.kind.${mark.kind}`).toLocaleLowerCase();
    const editing = open.id !== undefined;
    const op = editing ? updateMarkOp(pages, open.id ?? "", mark) : addMarkOp(pages, newMarkId(), mark);
    await this.#viewer.edits.apply(
      [op],
      laterMessage(editing ? "pagemarks.step.update" : "pagemarks.step.add", { kind }),
    );
    if (this.#disposed) return;
    if (this.#state.dialog?.opening === open.opening) this.close();
    const where = whereOf(choice.pages, this.labels());
    this.#toast(
      editing
        ? laterMessage("pagemarks.toast.updated")
        : laterMessage(`pagemarks.toast.added.${choice.tab}`, { where }),
    );
  }

  /** Takes the mark `id` off every page it is on, as one undo step. */
  async remove(id: string): Promise<void> {
    const group = this.#groups.find((g) => g.id === id);
    if (group === undefined) return;
    const kind = laterMessage(`pagemarks.kind.${kindOf(group.first)}`).toLocaleLowerCase();
    const op = deleteMarkOp(
      group.pages.map((i) => this.#content.pageIdOf(i)),
      id,
    );
    try {
      await this.#viewer.edits.apply([op], laterMessage("pagemarks.step.remove", { kind }));
    } catch (error) {
      if (!this.#disposed) {
        this.#host.toasts.add({ message: laterMessage("pagemarks.failed", { reason: reasonOf(error) }) });
      }
      return;
    }
    if (this.#disposed) return;
    this.close();
    this.#toast(laterMessage("pagemarks.toast.removed"));
  }

  #toast(message: string): void {
    this.#host.toasts.add({
      message,
      action: { label: laterMessage("pagemarks.toast.undo"), onPress: () => void this.#viewer.edits.undo() },
    });
  }
}

/** A watermark on one page: the probe `wouldViolate` classifies, to learn what saving a mark would break. */
function probeOp(page: string) {
  return addMarkOp([page], "probe", { kind: "watermark", spec: { mark: { text: { text: "x", size: 12 } } } });
}
