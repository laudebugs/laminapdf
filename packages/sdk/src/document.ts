// Document: open, read, edit with ops (transactions, undo), save. A thin layer over
// WasmDocument (ADR 0028 F12): every call is synchronous and throws LaminaPdfError. Documents,
// pages and save jobs are handles (internal/handle.ts): a page or save job is freed with its
// document.
import type { Op as BaseOp, WasmDocument, WasmPage, WasmPreparedSignature, WasmSaveJob } from "@laminapdf/wasm/base";
import type { WasmDocument as ExtractWasmDocument, PageTextJs, WasmExtractJob } from "@laminapdf/wasm/extract";
import type { DocumentContent } from "./content.js";
import {
  type ContentsListing,
  type ContentsPage,
  type ContentsPageOptions,
  type ContentsPlacement,
  layOutContentsPage,
  parseListing,
} from "./contents.js";
import { isLaminaPdfError, type LaminaPdfWarning, packageError } from "./errors.js";
import { type ExtractFormat, type ExtractOptions, type ExtractResult, parseExtract } from "./extract.js";
import { ExtractJob, type ExtractJobOptions } from "./extract-job.js";
import { type BaseGlue, extractsText, inTextModule, readingModule } from "./init.js";
import { Handle, watch } from "./internal/handle.js";
import type { Instance } from "./internal/instance.js";
import type { Reflow } from "./reflow.js";
import { type RangeOptions, type RangeSource, type RangeState, settle, wholeBytes } from "./source/range.js";
import { type CommentSummaryOptions, commentSummaryOf } from "./summary.js";
import { PageText, type TextOptions } from "./text.js";
import {
  type AddedSource,
  type Carry,
  type ClaimsToRemove,
  type CropMargins,
  cropPagesOp,
  type DeletePagesOptions,
  deleteAttachmentOp,
  deletePagesOp,
  duplicatePagesOp,
  type InsertBlankPagesOptions,
  insertBlankPagesOp,
  insertPagesFromOp,
  type MergeOptions,
  type MergeSource,
  type MetadataEditOptions,
  type MetadataRemoveOptions,
  mergeDocumentsOp,
  movePagesOp,
  type OrientationMethod,
  type PageBoxes,
  type PageOrientation,
  type PagePosition,
  type PageSize,
  type ResizePagesOptions,
  type RotatePagesOptions,
  type Rotation,
  removeConformanceClaimsOp,
  removeEncryptionOp,
  removeMetadataOp,
  removeXmpPropertyOp,
  replacePagesOp,
  replaceXmpPacketOp,
  resizePagesOp,
  reversePagesOp,
  rotatePagesOp,
  sanitiseOp,
  setEncryptionOp,
  setInitialViewOp,
  setMetadataOp,
  setOrientationOp,
  setPageBoxesOp,
  setPageLabelsOp,
  setXmpPropertyOp,
  Transaction,
  updateAttachmentOp,
  type XmpEditOptions,
} from "./transaction.js";
import type {
  AddAnnot,
  AddLink,
  AnnotCommon,
  AnnotFont,
  ArticleThread,
  AttachFileOp,
  AttachFileOptions,
  AttachmentFile,
  AttachmentPatch,
  Collection,
  ColorProfiles,
  CommentThread,
  ConformanceClaims,
  CosValue,
  DocumentAttachment,
  DocumentFont,
  DocumentInfo,
  DocumentMetadata,
  DocumentProperties,
  Edited,
  EncryptionInfo,
  EncryptionOptions,
  ExplicitDestination,
  ExportCommentsOptions,
  ExtractedImages,
  FieldAction,
  FieldBehaviour,
  FieldCheck,
  FieldSuggestion,
  FillOptions,
  FlattenIntent,
  FlattenScope,
  FormDataFormat,
  FormDataJson,
  FormDataReport,
  FormFields,
  FormScript,
  ImageOptions,
  ImportCommentsOptions,
  Imported,
  ImportSummary,
  InitialView,
  InitialViewPatch,
  InspectedObject,
  LineEnding,
  MarkRedaction,
  MarkupKind,
  MetadataKey,
  MetadataPatch,
  NamedDestination,
  NoteIcon,
  ObjectEntry,
  Op,
  OpenOptions,
  OpLog,
  OutlineNode,
  OutlineTarget,
  PageAnnotation,
  PageBoxesRead,
  PageInfo,
  PageLabelRange,
  PageLink,
  PlannedSave,
  PolyKind,
  PreparedSignature,
  Progress,
  RawSignatureSigner,
  RedactArea,
  RedactMark,
  RedactSelection,
  Referrer,
  Reverted,
  Revision,
  RevisionChange,
  RichText,
  SanitiseCategory,
  SanitiseReport,
  SaveOptions,
  SaveReport,
  ShapeKind,
  SignatureAnswer,
  SignatureCheck,
  SignatureReport,
  SignatureSigner,
  StampKind,
  StreamBytes,
  StructureNode,
  SubmitRequest,
  TabOrder,
  Target,
  TargetView,
  TextBox,
  TextReplacement,
  TextRunRef,
  ValidateOptions,
  Violation,
  Xfa,
  XfaFacts,
  XmpText,
  XmpValue,
} from "./types.js";

/** The `fonts` field of an `editText` op: absent when none are given. */
function fontsArg(fonts: readonly AnnotFont[] | undefined): { fonts?: AnnotFont[] } {
  return fonts && fonts.length > 0 ? { fonts: [...fonts] } : {};
}

/** `signer` with each certificate's `der` as bytes: the records carry byte values in an array. */
function withBytes(signer: RawSignatureSigner): SignatureSigner {
  const certificate = (c: RawSignatureSigner["certificate"]) => ({ ...c, der: Uint8Array.from(c.der) });
  return { certificate: certificate(signer.certificate), chain: signer.chain.map(certificate) };
}

function isThenable(value: unknown): boolean {
  return (
    (typeof value === "object" || typeof value === "function") &&
    value !== null &&
    typeof (value as { then?: unknown }).then === "function"
  );
}

/** How many warnings one cursor call fetches. */
const WARNING_BATCH = 256;

function bytesOf(input: Uint8Array | ArrayBuffer): Uint8Array {
  return input instanceof Uint8Array ? input : new Uint8Array(input);
}

/**
 * One file {@link Document.merge} brings in: its bytes, its password when it is encrypted, and
 * the name of the bookmark that holds its bookmarks (the file's own title when left out). The
 * merged document holds the engine's copy of the password until it is freed; JavaScript can't
 * wipe the `password` string, as for {@link Document.open}.
 *
 * @since 0.3.0
 */
export interface MergeInput {
  readonly bytes: Uint8Array | ArrayBuffer;
  readonly password?: string;
  readonly title?: string;
}

/**
 * Where {@link Document.split} cuts a document: every `count` pages, at the lists of page IDs in
 * `ranges`, or where the bookmarks at depth `bookmarks` (1: the top level) begin.
 *
 * @since 0.3.0
 */
export type SplitBy =
  | { readonly count: number }
  | { readonly ranges: readonly (readonly string[])[] }
  | { readonly bookmarks: number };

/**
 * The open options to try, in order: as given, then, when the password's NFKC form differs, with
 * that form (tried only after `wrong-password`). R5/R6 passwords are prepared with SASLprep,
 * whose normalisation the WebAssembly modules leave out, while R2–R4 passwords must reach
 * the core unchanged.
 */
function passwordAttempts<O extends OpenOptions>(options: O): O[] {
  const password = options.password;
  const nfkc = password?.normalize("NFKC");
  return password === undefined || nfkc === undefined || nfkc === password
    ? [options]
    : [options, { ...options, password: nfkc }];
}

/** Whether a failed attempt should be followed by the next one. */
function tryNext(e: unknown, attempt: number, attempts: number): boolean {
  return attempt + 1 < attempts && isLaminaPdfError(e, "wrong-password");
}

/**
 * A page of a {@link Document}, held by its ID: moving pages doesn't retarget it.
 * Freed with its document; every call after that throws `disposed`.
 *
 * @since 0.2.0
 */
export class PageRef extends Handle<BaseGlue> {
  readonly #page: WasmPage;

  /** @internal */
  constructor(page: WasmPage, doc: Document, instance: Instance<BaseGlue>) {
    super("PageRef", instance, doc);
    this.#page = page;
  }

  /**
   * The page's stable ID (`p12.0`).
   *
   * @since 0.2.0
   */
  get id(): string {
    return this.call(() => this.#page.id);
  }

  /**
   * The page's current 0-based index. @throws {@link LaminaPdfError} `unknown-page` when it is gone.
   *
   * @since 0.2.0
   */
  get index(): number {
    return this.call(() => this.#page.index());
  }

  /**
   * The page's facts now. @throws {@link LaminaPdfError} `unknown-page` when it is gone.
   *
   * @since 0.2.0
   */
  get info(): PageInfo {
    return this.call(() => this.#page.info());
  }

  /**
   * The page's text: lines in reading order, runs, and every glyph's quad in page space.
   * Needs a document opened while the extract or text module was loaded.
   *
   * @example
   * ```ts
   * await init({ extract: true });
   * const doc = Document.open(bytes);
   * const text = doc.page(0).text().text();
   * ```
   * @param options - `skipInvisible` leaves out invisible text (OCR layers).
   * @throws {@link LaminaPdfError} `extract-module-not-loaded` for a document opened in the base
   *   module; `unknown-page`; reading errors (`data-pending` for a range document: use `ensure`).
   *
   * @since 0.2.0
   */
  text(options?: TextOptions): PageText {
    this.assertLive();
    const page = this.#page as WasmPage & { text?: (options: TextOptions | undefined) => PageTextJs };
    if (typeof page.text !== "function") {
      throw packageError(
        "extract-module-not-loaded",
        "page.text() needs a document opened while the extract or text module was loaded",
      );
    }
    const extract = page.text.bind(page);
    return new PageText(this.call(() => extract(options)));
  }

  protected release(): void {
    this.#page.free();
  }
}

/**
 * `options` with the 32 random bytes a save that encrypts draws from: `crypto.getRandomValues`,
 * unless the caller gave `entropySeed` (a fixed one writes a repeatable file, with keys anyone can
 * guess: for tests). The core has no source of randomness of its own, so every save asks for them.
 */
function withEntropy(options: SaveOptions | undefined): SaveOptions {
  if (options?.entropySeed !== undefined) return options;
  const seed = crypto.getRandomValues(new Uint8Array(32));
  const entropySeed = Array.from(seed, (byte) => byte.toString(16).padStart(2, "0")).join("");
  return { ...options, entropySeed };
}

/**
 * A save in progress, stepped by the caller with a budget of work units. Freed with
 * its document; every call after that throws `disposed`.
 *
 * @since 0.2.0
 */
export class SaveJob extends Handle<BaseGlue> {
  readonly #job: WasmSaveJob;

  /** @internal */
  constructor(job: WasmSaveJob, doc: Document, instance: Instance<BaseGlue>) {
    super("SaveJob", instance, doc);
    this.#job = job;
  }

  /**
   * Runs at most `budget` work units.
   *
   * @returns `{ state: "progress", … }`, or `{ state: "done", bytes, report }` at the end.
   * @throws {@link LaminaPdfError} `cancelled`, `document-changed`, `job-finished`, or the save's errors.
   *
   * @since 0.2.0
   */
  step(
    budget: number,
  ):
    | ({ readonly state: "progress" } & Progress)
    | { readonly state: "done"; readonly bytes: Uint8Array<ArrayBuffer>; readonly report: SaveReport } {
    return this.call(() => this.#job.step(budget));
  }

  /**
   * Stops the job: its next step fails with `cancelled`.
   *
   * @since 0.2.0
   */
  cancel(): void {
    this.call(() => this.#job.cancel());
  }

  protected release(): void {
    this.#job.free();
  }
}

/**
 * An open PDF: read it, edit it with ops (atomic transactions with undo), save it. It holds
 * WebAssembly memory: free it with `using` or {@link Document.free} (an alias).
 *
 * @example
 * ```ts
 * await init();
 * using doc = Document.open(bytes);
 * doc.transact((tx) => tx.setInfo({ title: "Final" }));
 * const updated = doc.save({ mode: "incremental" });
 * ```
 *
 * @since 0.2.0
 */
export class Document extends Handle<BaseGlue> {
  readonly #doc: WasmDocument;
  /** Set for a document opened with {@link Document.openRange}: where more bytes come from. */
  readonly #range: RangeState | undefined;
  /** Whether a `transact` callback of this document is running. */
  #transacting = false;
  /** The signature `prepareSignature` made, until `finishSignature` spends it. */
  #prepared: WasmPreparedSignature | undefined;

  /**
   * @internal Wraps a raw document (from `open`, `openRange` or `Builder.finish`) of `instance`.
   */
  constructor(doc: WasmDocument, instance: Instance<BaseGlue>, range?: RangeState) {
    super("Document", instance);
    this.#doc = doc;
    this.#range = range;
    watch(this, "Document");
  }

  /**
   * Opens a document whose bytes are fetched range by range ({@link httpRangeSource},
   * {@link callbackSource}): only what the open needs is fetched (the end of the file, the xref,
   * the catalog). Calls on the document stay synchronous; one that needs bytes not fetched yet
   * throws `data-pending` with `ranges`, so wrap later reads in {@link Document.ensure}.
   *
   * @param source - the file (or a promise of it, as `httpRangeSource` returns).
   * @param options - open options (password, strict, limits) and fetch options.
   * @returns the document, once open has everything it needs.
   * @throws {@link LaminaPdfError} as {@link Document.open}; `data-pending` when fetching made no
   *   progress or `maxRounds` ran out; `source-budget-exceeded`; the source's own errors
   *   (`fetch-failed`, `source-changed`); the signal's reason when aborted.
   *
   * @since 0.2.0
   */
  static async openRange(
    source: RangeSource | Promise<RangeSource>,
    options: OpenOptions & RangeOptions = {},
  ): Promise<Document> {
    // The source first: a rejected source promise must not go unhandled behind not-initialized.
    const src = await source;
    const { signal, blockSize, readahead, maxRounds, budget, ...open } = options;
    // A server that ignored Range from the start sent the whole file: open those bytes as they
    // are, rather than copying them into a sparse source as well.
    const whole = wholeBytes(src);
    if (whole !== undefined) return Document.open(whole, open);
    const instance = readingModule();
    const sparse = instance.call((wasm) => new wasm.WasmSparseSource(src.size, budget));
    const state: RangeState = {
      instance,
      generation: instance.generation,
      sparse,
      source: src,
      blockSize: blockSize ?? src.blockSize ?? 4096,
      readahead: readahead ?? 0,
      maxRounds: maxRounds ?? 1024,
    };
    const attempts = passwordAttempts(open);
    try {
      for (let i = 0; ; i++) {
        try {
          return await settle(
            state,
            () =>
              new Document(
                instance.call((wasm) => {
                  instance.check(state.generation, "Document");
                  return wasm.WasmDocument.openSource(sparse, attempts[i]);
                }),
                instance,
                state,
              ),
            signal,
          );
        } catch (e) {
          if (!tryNext(e, i, attempts.length)) throw e;
        }
      }
    } catch (e) {
      // Nothing holds the fetched bytes now: free them at once rather than at collection, unless
      // their instance was replaced (a trap, or reset() during a fetch).
      if (instance.owns(state.generation)) sparse.free();
      throw e;
    }
  }

  /**
   * Runs a synchronous call on this document, fetching what it needs first: for a document
   * from {@link Document.openRange}, a `data-pending` makes it fetch the ranges asked for and
   * call `f` again. For other documents it just returns `f()`.
   *
   * @example
   * ```ts
   * const doc = await Document.openRange(httpRangeSource(url));
   * const pages = await doc.ensure(() => doc.pages);
   * ```
   * @param f - the call (it may run several times; keep it free of side effects). An async
   *   function works too: its `data-pending` rejections are caught the same way.
   * @param options - `signal` aborts this call's fetches (the open's signal applies to the open
   *   only).
   * @returns what `f` returns.
   * @throws what `f` throws, and as {@link Document.openRange}.
   *
   * @since 0.2.0
   */
  async ensure<T>(f: () => T | Promise<T>, options: { readonly signal?: AbortSignal } = {}): Promise<T> {
    this.assertLive();
    return this.#range === undefined ? f() : settle(this.#range, f, options.signal);
  }

  /**
   * Opens a document from its bytes (the bytes are copied into the WASM memory).
   *
   * The password is tried as given. When that fails with `wrong-password` and its NFKC form
   * differs, the NFKC form is tried too: R5/R6 passwords are prepared with SASLprep, whose
   * normalisation the WebAssembly modules leave out, while R2–R4 passwords must reach
   * the core unchanged.
   *
   * The engine holds the password until the document is freed, then overwrites its copy.
   * JavaScript can't overwrite a string, so the engine leaves `options.password` and its NFKC
   * form readable in memory until the runtime reuses it.
   *
   * @param bytes - the PDF file.
   * @param options - password, strict mode, limits.
   * @returns the document.
   * @throws {@link LaminaPdfError} `not-pdf`, `password-required`, `wrong-password`, `limit-exceeded`,
   *   `strict`, …; `unknown-option` / `invalid-argument` for bad options; `not-initialized`.
   *
   * @since 0.2.0
   */
  static open(bytes: Uint8Array | ArrayBuffer, options?: OpenOptions): Document {
    const instance = readingModule();
    const data = bytesOf(bytes);
    const attempts = passwordAttempts(options ?? {});
    for (let i = 0; ; i++) {
      try {
        return new Document(
          instance.call((wasm) => wasm.WasmDocument.openBytes(data, attempts[i])),
          instance,
        );
      } catch (e) {
        if (!tryNext(e, i, attempts.length)) throw e;
      }
    }
  }

  /**
   * A new document of `inputs` one after another: each file's pages with their annotations, form
   * fields, named destinations, layers and page labels, and its bookmarks as `options.outline`
   * says (by default under a bookmark named after the file: its `title`, else the file's own
   * title). An encrypted file opens with its `password`. Saving it writes a whole file with no
   * password.
   *
   * @throws {@link LaminaPdfError} `wrong-password`, `password-required`, and the errors of a file
   *   that doesn't open; `owner-password-required` for an encrypted file opened with a password
   *   that restricts what it allows, unless it allows copying (decided by the owner, #900):
   *   give its permissions password instead.
   *
   * @since 0.3.0
   */
  static merge(inputs: readonly MergeInput[], options?: MergeOptions): Document {
    const instance = readingModule();
    const raw = (nfkc: boolean) =>
      inputs.map((input) => ({
        bytes: bytesOf(input.bytes),
        ...(input.password === undefined ? {} : { password: nfkc ? input.password.normalize("NFKC") : input.password }),
        ...(input.title === undefined ? {} : { title: input.title }),
      }));
    // As `open` does: the passwords as given, then in their NFKC form after `wrong-password`.
    const retry = inputs.some((i) => i.password !== undefined && i.password.normalize("NFKC") !== i.password);
    const attempts = retry ? [false, true] : [false];
    for (let i = 0; ; i++) {
      try {
        const list = raw(attempts[i] ?? false);
        return new Document(
          instance.call((wasm) => wasm.WasmDocument.merge(list, options)),
          instance,
        );
      } catch (e) {
        if (!tryNext(e, i, attempts.length)) throw e;
      }
    }
  }

  /**
   * Whether `page(i).text()` works on this document: it was opened or built while the extract or
   * the text module was loaded. A document opened before the module loaded stays in the base
   * module; save and reopen it to move it.
   *
   * @since 0.2.0
   */
  get canExtractText(): boolean {
    this.assertLive();
    return extractsText(this.#doc);
  }

  /**
   * Whether this document lays out text in any font, which it does when it was opened or built
   * with the text module loaded. Then a text box can use a font given by its bytes (`addBlob`)
   * or fallback fonts. When `hasText` is false, text boxes take only Helvetica, Times and
   * Courier where {@link Document.canExtractText} is true, and are refused in the base module.
   *
   * @since 0.7.0
   */
  get hasText(): boolean {
    this.assertLive();
    return inTextModule(this.#doc);
  }

  /**
   * The number of pages. @throws {@link LaminaPdfError} reading errors.
   *
   * @since 0.2.0
   */
  get pageCount(): number {
    return this.call(() => this.#doc.pageCount());
  }

  /**
   * Every page's facts, in order (one page-tree walk). @throws {@link LaminaPdfError} reading errors.
   *
   * @since 0.2.0
   */
  get pages(): readonly PageInfo[] {
    return this.call(() => this.#doc.pageInfos());
  }

  /**
   * Page `index`'s facts.
   *
   * @throws {@link LaminaPdfError} `page-index-out-of-range`.
   *
   * @since 0.2.0
   */
  pageInfo(index: number): PageInfo {
    return this.call(() => this.#doc.pageInfo(index));
  }

  /**
   * A handle on page `index` that follows the page by its ID.
   *
   * @throws {@link LaminaPdfError} `page-index-out-of-range`.
   *
   * @since 0.2.0
   */
  page(index: number): PageRef {
    return new PageRef(
      this.call(() => this.#doc.page(index)),
      this,
      this.instance,
    );
  }

  /**
   * A handle on the page with `id` (`p12.0`).
   *
   * @throws {@link LaminaPdfError} `invalid-argument`, `unknown-page`.
   *
   * @since 0.2.0
   */
  pageById(id: string): PageRef {
    return new PageRef(
      this.call(() => this.#doc.pageById(id)),
      this,
      this.instance,
    );
  }

  /**
   * The outline (bookmarks): its top-level items in order, each with its children, and where
   * each goes as a page and a view in page space; empty without one. Needs a document opened
   * while the extract or text module was loaded.
   *
   * @throws {@link LaminaPdfError} `extract-module-not-loaded` for a document opened in the base
   *   module; reading errors (`data-pending` for a range document: use `ensure`).
   *
   * @since 0.2.0
   */
  outline(): OutlineNode[] {
    return this.call(() => this.#extracting("doc.outline()").outline());
  }

  /**
   * Where the named destination `name` goes (the names a link or a `#nameddest=` address uses),
   * or `undefined` when the document has none by that name. Needs a document opened while the
   * extract or text module was loaded.
   *
   * @throws {@link LaminaPdfError} as {@link Document.outline}.
   *
   * @since 0.2.0
   */
  namedDestination(name: string): Target | undefined {
    return this.call(() => this.#extracting("doc.namedDestination()").namedDestination(name));
  }

  /**
   * How the document asks to be shown when it opens: the page and zoom, the panel, the page
   * layout and the window preferences. Needs a document opened while the extract or text module
   * was loaded.
   *
   * @throws {@link LaminaPdfError} as {@link Document.outline}.
   *
   * @since 0.3.0
   */
  initialView(): InitialView {
    return this.call(() => this.#extracting("doc.initialView()").initialView());
  }

  /**
   * The document's article threads in the catalog's order, each with its parts in reading
   * order; empty without any. Needs a document opened while the extract or text module was
   * loaded.
   *
   * @throws {@link LaminaPdfError} as {@link Document.outline}.
   *
   * @since 0.3.0
   */
  threads(): ArticleThread[] {
    return this.call(() => this.#extracting("doc.threads()").threads());
  }
  /**
   * Page `index`'s boxes in user space, as {@link Document.setPageBoxes} takes them. Needs a
   * document opened while the extract or text module was loaded.
   *
   * @throws {@link LaminaPdfError} `page-index-out-of-range`, and as {@link Document.outline}.
   *
   * @since 0.5.0
   */
  pageBoxes(index: number): PageBoxesRead {
    return this.call(() => this.#extracting("doc.pageBoxes()").pageBoxes(index));
  }

  /**
   * The document's page labels as ranges in page order, each naming its first page by ID, as
   * {@link Document.setPageLabels} takes them; empty when the document has none. Needs a
   * document opened while the extract or text module was loaded.
   *
   * @throws {@link LaminaPdfError} as {@link Document.outline}.
   *
   * @since 0.5.0
   */
  labelRanges(): PageLabelRange[] {
    return this.call(() => this.#extracting("doc.labelRanges()").labelRanges());
  }

  /**
   * The form's fields with their values, options and widgets, in the order the form lists them;
   * no fields when the document has no form. Give a field a value with a `setFieldValue` edit
   * through {@link Document.apply}. Needs a document opened while the extract or text module
   * was loaded.
   *
   * @throws {@link LaminaPdfError} as {@link Document.outline}.
   *
   * @since 0.6.0
   */
  formFields(): FormFields {
    return this.call(() => this.#extracting("doc.formFields()").formFields());
  }

  /**
   * The order Tab visits page `index`'s widgets in: by rows, by columns or by the structure
   * tree, as the page asks, else in the order the page lists them. Needs a document opened while
   * the extract or text module was loaded.
   *
   * @param index - The page, 0-based.
   * @throws {@link LaminaPdfError} `page-index-out-of-range`, and as {@link Document.outline}.
   *
   * @since 0.6.0
   */
  tabOrder(index: number): TabOrder {
    return this.call(() => this.#extracting("doc.tabOrder()").tabOrder(index));
  }

  /**
   * The form's XFA part, or `undefined` when it has none: its packets (`template`, `datasets`,
   * `config` and the rest) as bytes, and whether the form is `"static"` or `"dynamic"`. XFA is an
   * older Adobe format that Lamina PDF doesn't lay out. A dynamic form's pages are placeholders
   * only Adobe's apps replace, so there is nothing to fill; a static form's AcroForm fields fill
   * as usual, but Adobe's apps keep showing the XFA part's own answers. Take the part out with
   * the `removeXfa` edit through {@link Document.apply} (`{ op: "removeXfa", args: {} }`; one
   * undo step restores it). Needs a document opened while the extract or text module was loaded.
   *
   * @example
   * ```ts
   * const xfa = doc.xfa();
   * if (xfa?.kind === "static") doc.apply([{ op: "removeXfa", args: {} }]);
   * ```
   *
   * @throws {@link LaminaPdfError} as {@link Document.outline}; `invalid-op` from the edit when
   * the form has no XFA part, and `blocked` as {@link Document.apply} when a signature forbids it.
   *
   * @since 0.7.0
   */
  xfa(): Xfa | undefined {
    return this.call(() => this.#extracting("doc.xfa()").xfa());
  }

  /**
   * The form's XFA kind and what made it dynamic, without the packets, or `undefined` when it has
   * no XFA part: {@link Document.xfa} without copying every packet's bytes out. Needs a document
   * opened while the extract or text module was loaded.
   *
   * @throws {@link LaminaPdfError} as {@link Document.outline}.
   *
   * @since 0.7.0
   */
  xfaFacts(): XfaFacts | undefined {
    return this.call(() => this.#extracting("doc.xfaFacts()").xfaFacts());
  }

  /**
   * What field `id` does when a person presses it or moves the pointer over it, as typed data:
   * its `/A` and `/AA` actions through `/Next`, each with its trigger. Nothing runs: a script,
   * a launch, a file import and an action on another file are named and left alone, and an
   * address is text from the document, not yet checked. A field's keystroke, format, validate and
   * calculate scripts are its {@link Document.fieldBehaviour}, not listed here. Needs a document
   * opened while the extract or text module was loaded.
   *
   * @example
   * ```ts
   * const [press] = doc.formActions(button.id);
   * if (press?.action.type === "uri") console.log(`opens ${press.action.url}`);
   * ```
   *
   * @param id - The field's ID (`f12.0`).
   * @throws {@link LaminaPdfError} `invalid-argument`, `unknown-field`, and as {@link Document.outline}.
   *
   * @since 0.7.0
   */
  formActions(id: string): FieldAction[] {
    return this.call(() => this.#extracting("doc.formActions()").formActions(id));
  }

  /**
   * The request that action number `index` of field `id` (as {@link Document.formActions} lists
   * them, a `"submitForm"` action) would make on the form as it is now: where it goes, in what
   * format, the body and every field in it with its value, and the required fields still empty.
   * Nothing is sent and nothing changes: the reader shows this to the person and sends it only
   * after they confirm that one send. The body carries field values only, never the document, a
   * password field or a field flagged `NoExport`. Needs a document opened while the extract or
   * text module was loaded.
   *
   * @param id - The field's ID (`f12.0`).
   * @param index - The action's place in `formActions(id)`.
   * @throws {@link LaminaPdfError} `submit-pdf-refused` for an action that would send the whole
   * PDF, `submit-url-refused` for an address that isn't `https:` (a `mailto:` address is a
   * request with target `"mail"` and no data), `invalid-argument` for an index that isn't a
   * submit action, `unknown-field`, and as {@link Document.outline}.
   *
   * @since 0.7.0
   */
  submitRequest(id: string, index: number): SubmitRequest {
    return this.call(() => this.#extracting("doc.submitRequest()").submitRequest(id, index) as SubmitRequest);
  }

  /**
   * What field `id`'s keystroke, format, validate and calculate scripts do, as far as each is
   * one of Acrobat's helper calls; Lamina PDF runs no script. Needs a document opened while the
   * extract or text module was loaded.
   *
   * @param id - The field's ID (`f12.0`).
   * @throws {@link LaminaPdfError} `invalid-argument`, `unknown-field`, and as {@link Document.outline}.
   *
   * @since 0.6.0
   */
  fieldBehaviour(id: string): FieldBehaviour {
    return this.call(() => this.#extracting("doc.fieldBehaviour()").fieldBehaviour(id));
  }

  /**
   * `text` checked as field `id` would commit it, by its keystroke and validate helpers, and
   * what the field would show for it. Nothing changes. Needs a document opened while the
   * extract or text module was loaded.
   *
   * @param id - The field's ID (`f12.0`).
   * @param text - The text typed.
   * @throws {@link LaminaPdfError} as {@link Document.fieldBehaviour}.
   *
   * @since 0.6.0
   */
  validateField(id: string, text: string): FieldCheck {
    return this.call(() => this.#extracting("doc.validateField()").validateField(id, text));
  }

  /**
   * Whether field `id`'s keystroke helper takes `text` as the field's text while it is typed:
   * a number field takes `12.` but not `12a`. Every text, for a field without one. Needs a
   * document opened while the extract or text module was loaded.
   *
   * @param id - The field's ID (`f12.0`).
   * @param text - The field's text with the keystroke in it.
   * @throws {@link LaminaPdfError} as {@link Document.fieldBehaviour}.
   *
   * @since 0.6.0
   */
  fieldAccepts(id: string, text: string): boolean {
    return this.call(() => this.#extracting("doc.fieldAccepts()").fieldAccepts(id, text));
  }

  /**
   * The IDs of the form's calculated fields in the order {@link Document.calculate} runs them:
   * those the form's calculation order (`/CO`) lists first, in its order, then any it misses, in
   * the form's order. Set the order with a `setCalculationOrder` edit. Needs a document opened
   * while the extract or text module was loaded.
   *
   * @throws {@link LaminaPdfError} as {@link Document.outline}.
   *
   * @since 0.10.0
   */
  calculationOrder(): string[] {
    return this.call(() => this.#extracting("doc.calculationOrder()").calculationOrder());
  }

  /**
   * Runs the form's calculations once, in order, as one edit: each total whose value changes is
   * set, and totals a signature's lock covers are left as they are (`skippedCalculations`). A
   * `setFieldValue` edit does this already; call it for a form whose stored totals are stale.
   * Needs a document opened while the extract or text module was loaded.
   *
   * @throws {@link LaminaPdfError} `saved-not-rebased`, and as {@link Document.outline}.
   *
   * @since 0.6.0
   */
  calculate(): Edited {
    this.#notInTransaction("calculate");
    return this.call(() => this.#extracting("doc.calculate()").calculate());
  }

  /**
   * Fills the form from form data: `{ fields: { "<fully qualified name>": value } }`, where a
   * value is a string, `true` or `false` for a check box with one on-state, an array of strings
   * for a list box, or `null` for empty. It is the object {@link Document.exportFormData} writes
   * as JSON, so an export fills a form as it was. A button takes its on-state's name or export
   * value, a list its export values.
   *
   * The values go in as one edit, one undo step, and the form's calculations run once at the
   * end unless `options.calculate` is `false`. A name no field has (`unknown`), a field a
   * signature's lock covers (`locked`) and a value its field refuses (`refused`, with a code)
   * are listed and left out; the rest are filled. Needs a document opened while the extract or
   * text module was loaded.
   *
   * @example
   * ```ts
   * const { unknown, refused } = doc.fillForm({
   *   fields: { name: "Grace Hopper", agree: true, toppings: ["Cheese", "Olives"] },
   * });
   * if (unknown.length > 0) console.warn(`No fields named ${unknown.join(", ")}`);
   * ```
   *
   * @throws {@link LaminaPdfError} `invalid-argument` for options of the wrong shape;
   * `interchange-malformed` for a value of no kind a field takes (an object); as
   * {@link Document.apply}, after which nothing has changed.
   *
   * @since 0.7.0
   */
  fillForm(data: FormDataJson, options?: FillOptions): FormDataReport {
    this.#notInTransaction("fillForm");
    return this.call(() => this.#extracting("doc.fillForm()").fillForm(JSON.stringify(data), options));
  }

  /**
   * Fills the form from a form data file: JSON as {@link Document.fillForm} takes it, XFDF or
   * FDF, told apart by their first bytes, with fields matched by fully qualified name. As
   * {@link Document.fillForm} otherwise; an XFDF or FDF file's comments are left for
   * {@link Document.importAnnotations}.
   *
   * @throws {@link LaminaPdfError} `interchange-unknown-format`, `interchange-malformed` (its
   * `data.line` names where reading stopped), `interchange-dtd` and `interchange-too-large` for a
   * file that can't be read; as {@link Document.fillForm}.
   *
   * @since 0.7.0
   */
  importFormData(bytes: Uint8Array, options?: FillOptions): FormDataReport {
    this.#notInTransaction("importFormData");
    return this.call(() => this.#extracting("doc.importFormData()").importFormData(bytes, options));
  }

  /**
   * The form's values as a file: `"json"`, which {@link Document.fillForm} and
   * {@link Document.importFormData} read back, or `"xfdf"` and `"fdf"`, which other PDF apps
   * read. Every field but push buttons and signature fields is written, an empty one too. XFDF
   * and FDF record the document's `/ID` and the `file` name. Nothing in the document changes.
   *
   * @example
   * ```ts
   * const json = new TextDecoder().decode(doc.exportFormData("json"));
   * const answers = JSON.parse(json).fields;
   * ```
   *
   * @throws {@link LaminaPdfError} `invalid-argument` for a format it doesn't know; as
   * {@link Document.outline}.
   *
   * @since 0.7.0
   */
  exportFormData(format: FormDataFormat, file?: string): Uint8Array<ArrayBuffer> {
    return this.call(
      () => this.#extracting("doc.exportFormData()").exportFormData(format, file) as Uint8Array<ArrayBuffer>,
    );
  }

  /**
   * Gives fields their default values, or empties those without one, as a form's Reset button
   * does: the fields by ID (`f12.0`), or every field but push buttons and signature fields when
   * `fields` is left out. One edit; fields a signature's lock covers are skipped and listed.
   *
   * @throws {@link LaminaPdfError} `invalid-argument` for an ID that doesn't parse;
   * `unknown-field`; `field-is-signature`; as {@link Document.fillForm}.
   *
   * @since 0.7.0
   */
  resetFields(fields?: readonly string[]): FormDataReport {
    this.#notInTransaction("resetFields");
    return this.call(() =>
      this.#extracting("doc.resetFields()").resetFields(fields === undefined ? undefined : [...fields]),
    );
  }

  /**
   * Flattens form fields as one edit, one undo step: each field's widgets are drawn into their
   * pages with its answer, then the fields leave the form, so the answers can no longer change.
   * Pass the IDs {@link Document.formFields} gives (`f12.0`), or leave `fields` out to flatten
   * every field but signature fields and fields a signature's lock covers. A push button or
   * radio button with no appearance of its own stays, and `warnings` lists it
   * (`flatten-no-appearance`); the form's XFA part goes too, and `warnings` says so when fields
   * other than signatures are left (`xfa-removed`). The answers stay in the file's earlier revisions until a full
   * rewrite. Needs a document opened while the extract or text module was loaded; the
   * `flattenForm` op does the same in every module, for fields you name.
   *
   * @example
   * ```ts
   * doc.fillForm({ fields: { name: "Grace Hopper" } });
   * doc.flattenForm(undefined, "print");
   * const flat = doc.save({ mode: "fullRewrite" });
   * ```
   *
   * @throws {@link LaminaPdfError} `invalid-argument` for an ID that doesn't parse or an intent
   * of the wrong shape; `unknown-field`; `field-is-signature`; `appearance-unavailable`; as
   * {@link Document.apply}.
   *
   * @since 0.7.0
   */
  flattenForm(fields: readonly string[] | undefined, intent: FlattenIntent): Edited {
    this.#notInTransaction("flattenForm");
    return this.call(() =>
      this.#extracting("doc.flattenForm()").flattenForm(fields === undefined ? undefined : [...fields], intent),
    );
  }

  /**
   * Every script of the document: the document's, the pages', the annotations' and the
   * fields' JavaScript, and an XFA form's scripts, each with where it is, its size and whether
   * Lamina PDF handles it. Script text is never given. Needs a document opened while the
   * extract or text module was loaded.
   *
   * @throws {@link LaminaPdfError} as {@link Document.outline}.
   *
   * @since 0.6.0
   */
  formScripts(): FormScript[] {
    return this.call(() => this.#extracting("doc.formScripts()").formScripts());
  }

  /**
   * The images the pages draw, as files: JPEG and JPEG 2000 images as stored, byte for byte, the
   * rest decoded to PNG with their `/Decode`, colour space and mask applied. An image is given
   * once, on the first page that draws it; one that can't be decoded (a JBIG2 image, which the
   * modules don't decode, or an unsupported colour space) is in `skipped`, with why. Needs a
   * document opened while the extract or text module was loaded.
   *
   * @param options - `pages` (0-based) to read; every page by default.
   * @throws {@link LaminaPdfError} `page-index-out-of-range`, and as {@link Document.outline}.
   *
   * @since 0.4.0
   */
  extractImages(options: ImageOptions = {}): ExtractedImages {
    return this.call(() => this.#extracting("doc.extractImages()").extractImages(options));
  }

  /**
   * The fields page `page` (0-based) seems to ask for, as a flat form does: boxes, ruled lines,
   * runs of underscores and small squares, each with its kind, its box, the text beside it and
   * what made it a field. Areas an existing field's widget covers get none. Rules only, so the
   * same page gives the same list; a suggestion is data, and accepting one is a `createField`
   * op the caller makes. Needs a document opened while the extract or text module was loaded.
   *
   * @param page - The page's index (0-based).
   * @throws {@link LaminaPdfError} `page-index-out-of-range`, and as {@link Document.outline}.
   *
   * @since 0.7.0
   */
  suggestFields(page: number): FieldSuggestion[] {
    return this.call(() => this.#extracting("doc.suggestFields()").suggestFields(page));
  }

  /**
   * Every page's visible links as `laminapdf.links/1` JSON: each with its page, its rectangle in
   * page space, its `kind` and where it goes. Needs a document opened while the extract or text
   * module was loaded.
   *
   * @throws {@link LaminaPdfError} as {@link Document.outline}.
   *
   * @since 0.4.0
   */
  linksJson(): string {
    return this.call(() => this.#extracting("doc.linksJson()").linksJson());
  }

  /**
   * Every page's visible links as CSV (RFC 4180), a header row then a row a link. Needs a
   * document opened while the extract or text module was loaded.
   *
   * @throws {@link LaminaPdfError} as {@link Document.outline}.
   *
   * @since 0.4.0
   */
  linksCsv(): string {
    return this.call(() => this.#extracting("doc.linksCsv()").linksCsv());
  }

  /**
   * The outline as `laminapdf.outline/1` JSON, its items nested as the outline is. Needs a
   * document opened while the extract or text module was loaded.
   *
   * @throws {@link LaminaPdfError} as {@link Document.outline}.
   *
   * @since 0.4.0
   */
  outlineJson(): string {
    return this.call(() => this.#extracting("doc.outlineJson()").outlineJson());
  }

  /**
   * The outline as CSV (RFC 4180), a header row then a row an item in reading order, its depth
   * in `level`. Needs a document opened while the extract or text module was loaded.
   *
   * @throws {@link LaminaPdfError} as {@link Document.outline}.
   *
   * @since 0.4.0
   */
  outlineCsv(): string {
    return this.call(() => this.#extracting("doc.outlineCsv()").outlineCsv());
  }

  /**
   * Every named destination, sorted by name, with where each goes. Needs a document opened while
   * the extract or text module was loaded.
   *
   * @throws {@link LaminaPdfError} as {@link Document.outline}.
   *
   * @since 0.3.0
   */
  namedDestinations(): NamedDestination[] {
    return this.call(() => this.#extracting("doc.namedDestinations()").namedDestinations());
  }

  /**
   * A place in the viewer, page `page` (0-based) shown as `view` in page space, as the
   * destination a bookmark or a named destination takes: "set the destination to the current
   * view". Needs a document opened while the extract or text module was loaded.
   *
   * @throws {@link LaminaPdfError} `page-index-out-of-range`; as {@link Document.outline}.
   *
   * @since 0.3.0
   */
  destinationAt(page: number, view: TargetView): ExplicitDestination {
    return this.call(() => this.#extracting("doc.destinationAt()").destinationAt(page, view));
  }

  /**
   * The edit that adds a link on `area` of page `page` (0-based): a box in page space, `[x0, y0,
   * x1, y1]` from the page's top-left, such as one the user drew. The link goes to `target`; set
   * its `contents` (the description screen readers read) before applying it with
   * `{ op: "addLink", args }`. Needs a document opened while the extract or text module was
   * loaded.
   *
   * @throws {@link LaminaPdfError} `invalid-argument`, `page-index-out-of-range`; as
   * {@link Document.outline}.
   *
   * @since 0.3.0
   */
  linkOnArea(page: number, area: readonly [number, number, number, number], target: OutlineTarget): AddLink {
    return this.call(() => this.#extracting("doc.linkOnArea()").linkOnArea(page, [...area], target));
  }

  /**
   * The edit that adds a link on text of page `page`: `lines` are the text's boxes, one per line,
   * as a selection gives them, each `[x0, y0, x1, y1]` in page space. The link takes one area per
   * line, and in a tagged document it joins the structure tree around that text. Needs a document
   * opened while the extract or text module was loaded.
   *
   * @throws {@link LaminaPdfError} `invalid-argument`, `page-index-out-of-range`; as
   * {@link Document.outline}.
   *
   * @since 0.3.0
   */
  linkOnText(
    page: number,
    lines: readonly (readonly [number, number, number, number])[],
    target: OutlineTarget,
  ): AddLink {
    const boxes = lines.map((line) => [...line] as [number, number, number, number]);
    return this.call(() => this.#extracting("doc.linkOnText()").linkOnText(page, boxes, target));
  }

  /**
   * The edit that marks text of page `page` (0-based) with a highlight, underline, strike-out or
   * squiggly line: `lines` are the text's boxes, one per line, as a selection gives them, each
   * `[x0, y0, x1, y1]` in page space. Apply it with `{ op: "addAnnot", args }`. In a tagged
   * document the mark joins the structure tree after its text, and its description (`contents`,
   * what a screen reader reads) is that text; that needs the extract or text module.
   *
   * @throws {@link LaminaPdfError} `invalid-argument`, `invalid-op` (no lines),
   * `page-index-out-of-range`.
   *
   * @since 0.3.0
   */
  markText(page: number, kind: MarkupKind, lines: readonly (readonly [number, number, number, number])[]): AddAnnot {
    const boxes = lines.map((line) => [...line] as [number, number, number, number]);
    return this.call(() => this.#doc.markText(page, kind, boxes));
  }

  /**
   * The edit that marks text of page `page` (0-based) for redaction: `lines` are the text's
   * boxes, one per line, as a selection gives them, each `[x0, y0, x1, y1]` in page space. Apply
   * it with `{ op: "markRedaction", args }`. The mark holds geometry and a look (a black box by
   * default), never the text under it; nothing is removed until the marks are applied. Needs the
   * extract or text module.
   *
   * @example
   * ```ts
   * const args = doc.markRedaction(0, [[72, 80, 152, 94]]);
   * doc.apply([{ op: "markRedaction", args: { ...args, look: { fill: "#000000", overlayText: "Redacted" } } }]);
   * ```
   *
   * @throws {@link LaminaPdfError} `invalid-argument`, `invalid-op` (no lines),
   * `page-index-out-of-range`.
   *
   * @since 0.9.0
   */
  markRedaction(page: number, lines: readonly (readonly [number, number, number, number])[]): MarkRedaction {
    const boxes = lines.map((line) => [...line] as [number, number, number, number]);
    return this.call(() => this.#extracting("doc.markRedaction()").markRedaction(page, boxes));
  }

  /**
   * The edit that marks `area` (`[x0, y0, x1, y1]` in page space) of page `page` for redaction:
   * whatever is drawn there. Apply it with `{ op: "markRedaction", args }`. Needs the extract
   * or text module.
   *
   * @throws {@link LaminaPdfError} `invalid-argument`, `page-index-out-of-range`.
   *
   * @since 0.9.0
   */
  markRedactionArea(page: number, area: readonly [number, number, number, number]): MarkRedaction {
    return this.call(() => this.#extracting("doc.markRedactionArea()").markRedactionArea(page, [...area]));
  }

  /**
   * The redaction marks in page order, each with its review state (`"toReview"`, `"accepted"`,
   * `"rejected"`; a mark another tool made is to review), its boxes in page space and the text
   * under it now. Accept or reject a mark with `setReviewState`, change its look with
   * `updateAnnot` and a `redact` spec patch, delete it with `deleteAnnot`. Needs the extract or
   * text module.
   *
   * @throws {@link LaminaPdfError} the reading errors.
   *
   * @since 0.9.0
   */
  redactionMarks(): RedactMark[] {
    return this.call(() => this.#extracting("doc.redactionMarks()").redactionMarks());
  }

  /**
   * Exactly what the marks `areas` (each mark's `mark.area`) take on page `page`: every glyph
   * whose box meets one, whole words with them, the stretches they make on each line with the
   * fixed box applying draws instead, the parts of area marks over no text, and the terms they
   * suggest. A preview draws this; applying removes the same glyphs. Needs the extract or text
   * module.
   *
   * @example
   * ```ts
   * const accepted = doc.redactionMarks().filter((m) => m.review === "accepted" && m.page === 0);
   * const { stretches } = doc.redactionSelection(0, accepted.map((m) => m.mark.area));
   * ```
   *
   * @throws {@link LaminaPdfError} `invalid-argument`, `page-index-out-of-range`,
   * `limit-exceeded` and the page's reading errors.
   *
   * @since 0.9.0
   */
  redactionSelection(page: number, areas: readonly RedactArea[]): RedactSelection {
    return this.call(() => this.#extracting("doc.redactionSelection()").redactionSelection(page, [...areas]));
  }

  /**
   * The edit that puts a sticky note on page `page`: its `icon` (`"note"` by default) with its
   * upper-left corner at `at`, `[x, y]` in page space, and `comment` in the pop-up it opens.
   *
   * @throws {@link LaminaPdfError} `invalid-argument`, `page-index-out-of-range`.
   *
   * @since 0.3.0
   */
  noteAt(page: number, at: readonly [number, number], comment: string, icon?: NoteIcon): AddAnnot {
    return this.call(() => this.#doc.noteAt(page, [...at], comment, icon));
  }

  /**
   * The edit that puts a caret, a mark for where text goes, on page `page`, filling `area`
   * (`[x0, y0, x1, y1]` in page space).
   *
   * @throws {@link LaminaPdfError} `invalid-argument`, `page-index-out-of-range`.
   *
   * @since 0.3.0
   */
  caretAt(page: number, area: readonly [number, number, number, number]): AddAnnot {
    return this.call(() => this.#doc.caretAt(page, [...area]));
  }

  /**
   * The edit that draws freehand ink on page `page`: one stroke per list of points, each
   * `[x, y]` in page space, by a pen `width` points wide (1 by default), smoothed through the
   * points. Apply it with `{ op: "addAnnot", args }`. For a pressure-sensitive pen, give each of
   * the edit's `spec.strokes` its `widths`, one per point, before applying it.
   *
   * @throws {@link LaminaPdfError} `invalid-argument`, `page-index-out-of-range`.
   *
   * @since 0.5.0
   */
  inkAt(page: number, strokes: readonly (readonly (readonly [number, number])[])[], width = 1): AddAnnot {
    const lists = strokes.map((stroke) => stroke.map((p) => [...p] as [number, number]));
    return this.call(() => this.#doc.inkAt(page, lists, width));
  }

  /**
   * The edit that draws a square or circle on page `page` along `area` (`[x0, y0, x1, y1]` in
   * page space): a rectangle, or the ellipse inside the box. Set the edit's `spec.interior` to
   * fill it and `spec.border` for a dashed or cloudy outline.
   *
   * @throws {@link LaminaPdfError} `invalid-argument`, `page-index-out-of-range`.
   *
   * @since 0.5.0
   */
  shapeAt(page: number, kind: ShapeKind, area: readonly [number, number, number, number]): AddAnnot {
    return this.call(() => this.#doc.shapeAt(page, kind, [...area]));
  }

  /**
   * The edit that draws a line on page `page` from `from` to `to` (`[x, y]` in page space), with
   * `ends` at its start and end: an arrow is `["none", "closedArrow"]`.
   *
   * @throws {@link LaminaPdfError} `invalid-argument`, `page-index-out-of-range`.
   *
   * @since 0.5.0
   */
  lineAt(
    page: number,
    from: readonly [number, number],
    to: readonly [number, number],
    ends?: readonly [LineEnding, LineEnding],
  ): AddAnnot {
    return this.call(() => this.#doc.lineAt(page, [...from], [...to], ends === undefined ? undefined : [...ends]));
  }

  /**
   * The edit that draws a polygon (`"polygon"`, closed) or polyline (`"polyLine"`, open) on page
   * `page` through `vertices` (`[x, y]` in page space): at least three for a polygon, two for a
   * polyline.
   *
   * @throws {@link LaminaPdfError} `invalid-argument`, `page-index-out-of-range`.
   *
   * @since 0.5.0
   */
  polyAt(page: number, kind: PolyKind, vertices: readonly (readonly [number, number])[]): AddAnnot {
    return this.call(() =>
      this.#doc.polyAt(
        page,
        kind,
        vertices.map((p) => [...p] as [number, number]),
      ),
    );
  }

  /**
   * The edit that adds a text box on page `page` over `area` (`[x0, y0, x1, y1]` in page space)
   * holding `text`: a string, a paragraph per line, or {@link RichText} with bold and italic
   * spans. The box is in 12-point Helvetica with a 1-point border, upright as the page is shown;
   * set the edit's `spec.font`, `size`, `align`, `fill` or `border` before applying it. A font
   * given by its bytes (`addBlob`) and `spec.fallbacks` need the text module; in Helvetica,
   * Times and Courier any module but the base one draws the box.
   *
   * @throws {@link LaminaPdfError} `invalid-argument`, `page-index-out-of-range`.
   *
   * @since 0.5.0
   */
  textBoxAt(page: number, area: readonly [number, number, number, number], text: string | RichText): AddAnnot {
    return this.call(() => this.#doc.textBoxAt(page, [...area], text));
  }

  /**
   * The text box `id` (an annotation ID from {@link Document.pageAnnotations}) read back,
   * whichever app made it: where it is in page space, and its spec (text, font, size, alignment,
   * fill, border and kind). Change it with a `freeText` patch to `updateAnnot`. `undefined` for
   * an annotation of another kind. Needs a document opened while the extract or text module was
   * loaded.
   *
   * @example
   * ```ts
   * const box = doc.textBox(id);
   * if (box) doc.apply([{ op: "updateAnnot", args: { id, spec: { type: "freeText", size: box.spec.size + 2 } } }]);
   * ```
   * @throws {@link LaminaPdfError} `extract-module-not-loaded` for a document opened in the base
   *   module; `unknown-annotation`; `annotation-not-editable` for a widget; `invalid-argument`
   *   for an ID that isn't one.
   *
   * @since 0.7.0
   */
  textBox(id: string): TextBox | undefined {
    return this.call(() => this.#extracting("doc.textBox()").textBox(id));
  }

  /**
   * The edit that stamps page `page` over `area` (`[x0, y0, x1, y1]` in page space), upright as
   * the page is shown: `{ standard: "approved" }` (any {@link StampName}, its name drawn in
   * capitals with no font), `{ image: id }` (a JPEG or PNG added with {@link Document.addBlob},
   * fitted to the box) or `{ dynamic: { lines, style } }` (lines already filled in, such as
   * `["APPROVED", "by R. Osei, 29 Oct 2026"]`, set in Helvetica, which needs any module but the
   * base one). The stamp's `contents`, which a screen reader reads, is its name or its lines
   * unless the edit's `common.contents` gives one.
   *
   * @example
   * ```ts
   * const stamp = doc.stampAt(0, [300, 60, 480, 110], { standard: "approved" });
   * doc.apply([{ op: "addAnnot", args: stamp }]);
   * ```
   * @throws {@link LaminaPdfError} `invalid-argument`, `page-index-out-of-range`.
   *
   * @since 0.6.0
   */
  stampAt(page: number, area: readonly [number, number, number, number], stamp: StampKind): AddAnnot {
    return this.call(() => this.#doc.stampAt(page, [...area], stamp));
  }

  /**
   * The edit that attaches `bytes` as the file `name` of type `mime` (`""` for none) at `at` on
   * page `page`: an icon whose upper-left corner is `at` (`[x, y]` in page space) holding the
   * file. The bytes are kept for the session as {@link Document.addBlob} keeps them; set
   * `spec.icon`, or `spec.file`'s `description` and dates, before applying the edit. On a file
   * that claims PDF/A-3, give `spec.file.modified`, or {@link Document.plan} warns
   * `pdfa-attachment-incomplete`.
   *
   * @throws {@link LaminaPdfError} `invalid-argument`, `page-index-out-of-range`.
   *
   * @since 0.6.0
   */
  attachFileAt(
    page: number,
    at: readonly [number, number],
    name: string,
    bytes: Uint8Array | ArrayBuffer,
    mime: string,
  ): AddAnnot {
    const data = bytesOf(bytes);
    return this.call(() => this.#doc.attachFileAt(page, [...at], name, data, mime));
  }

  /**
   * The edit that adds a callout on page `page`: a text box over `area` with a leader line
   * through `line` (`[x, y]` points in page space, from the point it points at, through an
   * optional knee, to the box), ending in an open arrow.
   *
   * @throws {@link LaminaPdfError} `invalid-argument`, `page-index-out-of-range`.
   *
   * @since 0.5.0
   */
  calloutAt(
    page: number,
    area: readonly [number, number, number, number],
    line: readonly (readonly [number, number])[],
    text: string | RichText,
  ): AddAnnot {
    const points = line.map((p) => [...p] as [number, number]);
    return this.call(() => this.#doc.calloutAt(page, [...area], points, text));
  }

  /**
   * Proposes replacing the text in `lines` of page `page` with `replacement`: a strike-out over
   * the text and a caret after it, grouped so they show, move and delete together. The caret
   * holds `replacement`. `common` (author, dates, colour…) goes to both. The two edits are
   * applied at once, as one undo step; the caret's ID is `createdAnnotations[0]`.
   *
   * @throws {@link LaminaPdfError} as {@link Document.markText}; as {@link Document.apply}.
   *
   * @since 0.3.0
   */
  replaceText(
    page: number,
    lines: readonly (readonly [number, number, number, number])[],
    replacement: string,
    common?: AnnotCommon,
  ): Edited {
    this.#notInTransaction("replaceText");
    const boxes = lines.map((line) => [...line] as [number, number, number, number]);
    return this.call(() => this.#doc.replaceText(page, boxes, replacement, common));
  }

  /**
   * What a properties view shows about the document: Info entries and dates, version, pages,
   * size, tagging, encryption and permissions, fonts, signatures (counted, not verified) and
   * whether it holds JavaScript, attachments or a form. It reads every object once, so call it
   * when the view opens. Needs a document opened while the extract or text module was loaded.
   *
   * @throws {@link LaminaPdfError} as {@link Document.outline}.
   *
   * @since 0.2.0
   */
  properties(): DocumentProperties {
    return this.call(() => this.#extracting("doc.properties()").properties());
  }

  /**
   * The version the file declares and the standards it claims: the header's and the catalog's
   * versions, and the PDF/A, PDF/UA and PDF/X claims. Each is claimed, not verified: nothing here
   * checks that the file meets the standard. Needs a document opened while the extract or text
   * module was loaded.
   *
   * @example
   * ```ts
   * const { pdfa } = doc.conformance();
   * if (pdfa !== undefined) console.log(`claims PDF/A-${pdfa.part}${pdfa.conformance ?? ""}`);
   * ```
   * @throws {@link LaminaPdfError} `extract-module-not-loaded`; reading errors.
   *
   * @since 0.6.0
   */
  conformance(): ConformanceClaims {
    return this.call(() => this.#extracting("doc.conformance()").conformance());
  }

  /**
   * The fonts the pages `pages` (0-based; every page when absent) use, once each: type, embedded
   * or subset, encoding, and whether a ToUnicode CMap maps their codes to text, with how many it
   * maps. Fonts in forms, patterns and annotations' appearances count. Needs a document opened
   * while the extract or text module was loaded.
   *
   * @throws {@link LaminaPdfError} `page-index-out-of-range`; as {@link Document.conformance}.
   *
   * @since 0.6.0
   */
  fonts(pages?: readonly number[]): DocumentFont[] {
    return this.call(() => this.#extracting("doc.fonts()").fonts(pages === undefined ? undefined : [...pages]));
  }

  /**
   * The output intents and every ICC profile the document carries, each profile with what its
   * header says. It reads every object once, so call it when a view opens. Needs a document
   * opened while the extract or text module was loaded.
   *
   * @throws {@link LaminaPdfError} as {@link Document.conformance}.
   *
   * @since 0.6.0
   */
  colorProfiles(): ColorProfiles {
    return this.call(() => this.#extracting("doc.colorProfiles()").colorProfiles());
  }

  /**
   * The trailer as it is now (for a cross-reference stream, the stream's dictionary): a
   * `dictionary` value with `/Root`, `/Info`, `/ID` and `/Size`, the root of the object graph.
   * Needs a document opened while the extract or text module was loaded.
   *
   * @throws {@link LaminaPdfError} `extract-module-not-loaded`.
   *
   * @since 0.6.0
   */
  trailer(): CosValue {
    return this.call(() => this.#extracting("doc.trailer()").trailer());
  }

  /**
   * Every object that exists now, by ascending number, with its kind, `/Type` and where it is
   * stored. Each is read once (object streams decoded within the document's limits); one that
   * can't be read is listed as `null`. Needs a document opened while the extract or text module
   * was loaded.
   *
   * @throws {@link LaminaPdfError} as {@link Document.conformance}.
   *
   * @since 0.6.0
   */
  objects(): ObjectEntry[] {
    return this.call(() => this.#extracting("doc.objects()").objects());
  }

  /**
   * How many revisions the file has: 1 for a file never updated, or one whose cross-reference
   * table was rebuilt; each incremental update adds one. Needs a document opened while the
   * extract or text module was loaded.
   *
   * @throws {@link LaminaPdfError} as {@link Document.conformance}.
   *
   * @since 0.6.0
   */
  revisionCount(): number {
    return this.call(() => this.#extracting("doc.revisionCount()").revisionCount());
  }

  /**
   * How many objects exist now, without reading any. Needs a document opened while the extract
   * or text module was loaded.
   *
   * @throws {@link LaminaPdfError} `extract-module-not-loaded`.
   *
   * @since 0.6.0
   */
  objectCount(): number {
    return this.call(() => this.#extracting("doc.objectCount()").objectCount());
  }

  /**
   * Object `num`'s number, kind, `/Type` and where it is stored, read alone; `undefined` when the
   * document has no such object. Needs a document opened while the extract or text module was
   * loaded.
   *
   * @throws {@link LaminaPdfError} as {@link Document.conformance}.
   *
   * @since 0.6.0
   */
  objectEntry(num: number): ObjectEntry | undefined {
    return this.call(() => this.#extracting("doc.objectEntry()").objectEntry(num));
  }

  /**
   * Object `num` with its value, its stream's filters and the revision that last wrote it;
   * `undefined` when the document has no such object. Needs a document opened while the extract
   * or text module was loaded.
   *
   * @throws {@link LaminaPdfError} as {@link Document.conformance}.
   *
   * @since 0.6.0
   */
  object(num: number): InspectedObject | undefined {
    return this.call(() => this.#extracting("doc.object()").object(num));
  }

  /**
   * The first `max` bytes of stream object `num`, `"raw"` (as stored) or `"decoded"`, with the
   * stream's whole length in that view; `undefined` when object `num` isn't a stream. A decoded
   * stream is decoded only as far as `max` and one byte more, so `total` is absent for a longer
   * one. Decoding never goes past the document's limits: with `max` past them, a stream that
   * decodes to more is refused, and its raw bytes can still be read. Needs a document opened while the extract or text module was loaded.
   *
   * @example
   * ```ts
   * const start = doc.streamBytes(14, "decoded", 1 << 20);
   * if (start !== undefined) console.log(new TextDecoder().decode(start.bytes));
   * ```
   * @throws {@link LaminaPdfError} `limit-exceeded` when `max` is past `maxStreamDecoded` and
   *   the stream decodes to more; decoding errors; as {@link Document.conformance}.
   *
   * @since 0.6.0
   */
  streamBytes(num: number, view: "raw" | "decoded", max: number): StreamBytes | undefined {
    return this.call(() => this.#extracting("doc.streamBytes()").streamBytes(num, view, max));
  }

  /**
   * The places that refer to object `num`: the trailer's keys, then each object's, with the path
   * to the reference inside it (`/Kids[2]`). The first call reads every object to index them;
   * later calls reuse the index until the document changes. Needs a document opened while the
   * extract or text module was loaded.
   *
   * @throws {@link LaminaPdfError} as {@link Document.conformance}.
   *
   * @since 0.6.0
   */
  referencesTo(num: number): Referrer[] {
    return this.call(() => this.#extracting("doc.referencesTo()").referencesTo(num));
  }

  /**
   * Object `num` written as PDF syntax (`12 0 obj … endobj`), to copy as text, a stream's data
   * left out; `undefined` when the document has no such object. Needs a document opened while
   * the extract or text module was loaded.
   *
   * @throws {@link LaminaPdfError} as {@link Document.conformance}.
   *
   * @since 0.6.0
   */
  objectSyntax(num: number): string | undefined {
    return this.call(() => this.#extracting("doc.objectSyntax()").objectSyntax(num));
  }

  /**
   * The file's revisions, oldest first: each incremental update adds one, with the objects it
   * added, changed and freed, and whether a signature covers exactly it (counted, not verified).
   * Empty for a file whose cross-reference table had to be rebuilt. Needs a document opened while
   * the extract or text module was loaded.
   *
   * @throws {@link LaminaPdfError} as {@link Document.conformance}.
   *
   * @since 0.6.0
   */
  revisions(): Revision[] {
    return this.call(() => this.#extracting("doc.revisions()").revisions());
  }

  /**
   * The visible links on page `index` (0-based), in the page's annotation order, each with what
   * following it does. Nothing is run: a link to a `Launch` or `JavaScript` action is reported as
   * `"unsupported"`. Needs a document opened while the extract or text module was loaded.
   *
   * @throws {@link LaminaPdfError} `page-index-out-of-range`; as {@link Document.outline}.
   *
   * @since 0.2.0
   */
  pageLinks(index: number): PageLink[] {
    return this.call(() => this.#extracting("doc.pageLinks()").pageLinks(index));
  }

  /** A search's matches as the `replaceText` op names them: each page by its ID. */
  #replacements(edits: readonly TextReplacement[]): { page: string; run: TextRunRef; text: string }[] {
    return edits.map(({ page, run, text }) => ({ page: this.pageInfo(page).id, run, text }));
  }

  /**
   * What the pages draw, to select and change: `content.objects(index)`, `content.pathDetails(index, object)`, `content.textRuns(index)`,
   * `content.hitTest(index, at)`, `content.edit(index, edits)` and `content.editText(index, run, text)`. Reads need a document opened while the extract or
   * text module was loaded. And what Lamina PDF adds to them, in every module: `content.add(index, object)`,
   * `content.addText(index, text)`, `content.update(index, id, changes)`, `content.remove(index, id)` and `content.added(index)`; and
   * the marks it puts on many pages: `content.addWatermark(pages, mark)`, `content.addBackground`, `content.setHeaderFooter`, `content.applyBates`,
   * `content.updatePageMark`, `content.deletePageMark` and `content.pageMarks(index)`.
   *
   * @since 0.5.0
   */
  get content(): DocumentContent {
    return {
      objects: (index) => this.call(() => this.#extracting("doc.content.objects()").contentObjects(index)),
      pathDetails: (index, object) =>
        this.call(() => this.#extracting("doc.content.pathDetails()").pathDetails(index, object)),
      textRuns: (index) => this.call(() => this.#extracting("doc.content.textRuns()").textRuns(index)),
      hitTest: (index, at) =>
        this.call(() => {
          const doc = this.#extracting("doc.content.hitTest()");
          return at.length === 2 ? doc.hitTest(index, at[0], at[1]) : doc.hitTestRect(index, [...at]);
        }),
      edit: (index, edits) =>
        this.apply([{ op: "editContent", args: { page: this.pageInfo(index).id, edits: [...edits] } }]),
      editText: (index, run, text, fonts) =>
        this.apply([{ op: "editText", args: { page: this.pageInfo(index).id, run, text, ...fontsArg(fonts) } }]),
      planEditText: (index, run, text, fonts) =>
        this.call(() =>
          this.#extracting("doc.content.planEditText()").planEditText({
            page: this.pageInfo(index).id,
            run,
            text,
            ...fontsArg(fonts),
          }),
        ),
      replaceText: (edits, fonts) =>
        this.apply([{ op: "replaceText", args: { edits: this.#replacements(edits), ...fontsArg(fonts) } }]),
      planReplaceText: (edits, fonts) =>
        this.call(() =>
          this.#extracting("doc.content.planReplaceText()").planReplaceText({
            edits: this.#replacements(edits),
            ...fontsArg(fonts),
          }),
        ),
      setTextStyle: (index, runs, style) =>
        this.apply([{ op: "setTextStyle", args: { page: this.pageInfo(index).id, runs: [...runs], ...style } }]),
      setAlt: (index, object, alt) =>
        this.apply([{ op: "setAlt", args: { page: this.pageInfo(index).id, object, alt } }]),
      add: (index, object) =>
        this.apply([
          {
            op: "addContentObject",
            args: { ...object, matrix: [...object.matrix], page: this.pageInfo(index).id },
          },
        ]),
      addText: (index, { rect, runs, fonts, ...text }) =>
        this.apply([
          {
            op: "addText",
            args: {
              ...text,
              runs: [...runs],
              ...(fonts ? { fonts: [...fonts] } : {}),
              rect: [...rect],
              page: this.pageInfo(index).id,
            },
          },
        ]),
      update: (index, id, { matrix, crop, ...changes }) =>
        this.apply([
          {
            op: "updateContentObject",
            args: {
              ...changes,
              ...(matrix ? { matrix: [...matrix] } : {}),
              ...(crop !== undefined ? { crop: crop && [...crop] } : {}),
              id,
              page: this.pageInfo(index).id,
            },
          },
        ]),
      remove: (index, id) => this.apply([{ op: "deleteContentObject", args: { id, page: this.pageInfo(index).id } }]),
      added: (index) => this.call(() => this.#doc.addedObjects(index)),
      addWatermark: (pages, mark) =>
        this.apply([{ op: "addWatermark", args: { ...mark, pages: this.#pageIds(pages) } }]),
      addBackground: (pages, mark) =>
        this.apply([{ op: "addBackground", args: { ...mark, pages: this.#pageIds(pages) } }]),
      setHeaderFooter: (pages, { slots: [a, b, c, d, e, f], fonts, ...mark }) =>
        this.apply([
          {
            op: "setHeaderFooter",
            args: {
              ...mark,
              slots: [a, b, c, d, e, f],
              ...(fonts ? { fonts: [...fonts] } : {}),
              pages: this.#pageIds(pages),
            },
          },
        ]),
      applyBates: (pages, { fonts, ...mark }) =>
        this.apply([
          {
            op: "applyBates",
            args: { ...mark, ...(fonts ? { fonts: [...fonts] } : {}), pages: this.#pageIds(pages) },
          },
        ]),
      updatePageMark: (pages, id, mark, modified) =>
        this.apply([{ op: "updatePageMark", args: { id, mark, modified, pages: this.#pageIds(pages) } }]),
      deletePageMark: (pages, id) => this.apply([{ op: "deletePageMark", args: { id, pages: this.#pageIds(pages) } }]),
      pageMarks: (index) => this.call(() => this.#doc.pageMarks(index)),
      pageMarkPicture: (index, id) => this.call(() => this.#doc.pageMarkPicture(index, id)),
    };
  }

  /**
   * The annotations on page `index` (0-based), in the order of the page's annotation list, every
   * subtype included. Change one with the `updateAnnot` op (its text, author, flags, or a move by
   * `translate`) and delete one with `deleteAnnot`, which also deletes its pop-up, its replies
   * and the rest of its group. Needs a document opened while the extract or text module was
   * loaded.
   *
   * @throws {@link LaminaPdfError} `page-index-out-of-range`; as {@link Document.outline}.
   *
   * @since 0.3.0
   */
  pageAnnotations(index: number): PageAnnotation[] {
    return this.call(() => this.#extracting("doc.pageAnnotations()").pageAnnotations(index));
  }

  /**
   * The recording of the sound comment `id` (an annotation ID from
   * {@link Document.pageAnnotations}) as a WAV file, which every browser's `<audio>` plays:
   * raw, signed, μ-law and A-law samples at their own rate and channels. Needs a document opened
   * while the extract or text module was loaded.
   *
   * @example
   * ```ts
   * const wav = doc.soundAsWav(id);
   * audio.src = URL.createObjectURL(new Blob([wav], { type: "audio/wav" }));
   * ```
   * @throws {@link LaminaPdfError} `sound-unavailable` when it isn't a sound comment whose samples
   *   can be played; `limit-exceeded`; `invalid-argument` for an ID that isn't one.
   *
   * @since 0.6.0
   */
  soundAsWav(id: string): Uint8Array {
    return this.call(() => this.#extracting("doc.soundAsWav()").soundAsWav(id));
  }

  /**
   * The comments on `pages` (0-based; every page when left out) as threads in document order:
   * each comment with its replies, the annotations grouped with it, the review states set on it
   * and the latest of each, and the text a highlight or other text markup marks. A reply on
   * another page than its comment belongs to the comment's thread. Filter and search this list;
   * it changes nothing. Reply with the `addReply` op and set a status with `setReviewState`.
   * Needs a document opened while the extract or text module was loaded.
   *
   * @example
   * ```ts
   * const [thread] = doc.commentThreads();
   * doc.apply([{ op: "addReply", args: { parent: thread.comment.id, contents: "Fixed", author: "Ada" } }]);
   * doc.apply([{ op: "setReviewState", args: { target: thread.comment.id, state: "completed" } }]);
   * ```
   *
   * @throws {@link LaminaPdfError} `invalid-argument` for an index that isn't a whole number from
   * 0; `page-index-out-of-range`; as {@link Document.outline}.
   *
   * @since 0.4.1
   */
  commentThreads(pages?: readonly number[]): CommentThread[] {
    const wanted = pages === undefined ? undefined : [...pages];
    return this.call(() => this.#extracting("doc.commentThreads()").commentThreads(wanted));
  }

  /**
   * Deletes the annotations `ids` as one edit, one undo step: each with its pop-up, its replies
   * and the rest of its group. An ID that another's deletion already takes (a reply selected
   * with its comment) is left out, so the second delete never fails. Needs a document opened
   * while the extract or text module was loaded.
   *
   * @throws {@link LaminaPdfError} `unknown-annotation`, `annotation-not-editable`,
   * `annotation-locked`; as {@link Document.apply}.
   *
   * @since 0.4.1
   */
  deleteAnnotations(ids: readonly string[]): Edited {
    this.#notInTransaction("deleteAnnotations");
    return this.call(() => this.#extracting("doc.deleteAnnotations()").deleteAnnotations([...ids]));
  }

  /**
   * Flattens the annotations of `scope` as one edit, one undo step: each one's appearance is
   * drawn into its page, where it looks as before, and the annotation is removed with its pop-up
   * and its replies. An annotation hidden for `intent` stays as it is, and so does one that has
   * no appearance and is of a kind Lamina PDF can't draw, such as a file attachment, which
   * `warnings` lists (`flatten-no-appearance`). The comments stay in the file's earlier revisions until a full
   * rewrite. Needs a document opened while the extract or text module was loaded; the
   * `flattenAnnots` op does the same in every module, for annotations you name.
   *
   * @example
   * ```ts
   * doc.flattenAnnotations("all", "print");
   * const flat = doc.save({ mode: "fullRewrite" });
   * ```
   *
   * @throws {@link LaminaPdfError} `invalid-argument` for a scope or intent of the wrong shape;
   * `page-index-out-of-range`; `unknown-annotation`, `flatten-widget`, `annotation-locked`,
   * `annotation-not-editable`; as {@link Document.apply}.
   *
   * @since 0.6.0
   */
  flattenAnnotations(scope: FlattenScope, intent: FlattenIntent): Edited {
    this.#notInTransaction("flattenAnnotations");
    return this.call(() => this.#extracting("doc.flattenAnnotations()").flattenAnnotations(scope, intent));
  }

  /**
   * The document's comments as a file for another app: XFDF, which Acrobat and most PDF apps
   * import, FDF, or Markdown for a notes app, with the text each highlight marks as a quote.
   * Nothing in the document changes. XFDF and FDF keep each reply with its comment, carry
   * attached files, and record the document's `/ID` and `file` name. Needs a document opened
   * while the extract or text module was loaded.
   *
   * @example
   * ```ts
   * const xfdf = doc.exportAnnotations({ format: "xfdf", file: "report.pdf" });
   * const notes = new TextDecoder().decode(
   *   doc.exportAnnotations({ format: "markdown", comments: "highlightsAndNotes" }),
   * );
   * ```
   *
   * @throws {@link LaminaPdfError} `invalid-argument` for options of the wrong shape;
   * `page-index-out-of-range`; as {@link Document.outline}.
   *
   * @since 0.7.0
   */
  exportAnnotations(options: ExportCommentsOptions): Uint8Array<ArrayBuffer> {
    return this.call(
      () => this.#extracting("doc.exportAnnotations()").exportAnnotations(options) as Uint8Array<ArrayBuffer>,
    );
  }

  /**
   * What importing an XFDF or FDF file would do, without changing the document: how many
   * comments it adds and on which pages, how many it finds already here, and what it leaves out
   * or warns about. Needs a document opened while the extract or text module was loaded.
   *
   * @throws {@link LaminaPdfError} as {@link Document.importAnnotations}, except that nothing is
   * applied.
   *
   * @since 0.7.0
   */
  previewImport(bytes: Uint8Array, options?: ImportCommentsOptions): ImportSummary {
    return this.call(() => this.#extracting("doc.previewImport()").previewImport(bytes, options));
  }

  /**
   * Imports an XFDF or FDF file's comments as one edit, one undo step. Each comment gets an
   * appearance drawn by Lamina PDF and keeps the pop-up the file places; a reply goes with its
   * comment, and a status with what it is set on. What can't be made (a sound, a form field's
   * value, a comment for a page the document doesn't have) is listed in `summary.warnings`.
   * Needs a document opened while the extract or text module was loaded.
   *
   * @example
   * ```ts
   * const { summary } = doc.importAnnotations(xfdf, { mode: "merge" });
   * console.log(`${summary.added} comments added on pages ${summary.pages.join(", ")}`);
   * doc.undo(); // the whole import
   * ```
   *
   * @throws {@link LaminaPdfError} `interchange-unknown-format`, `interchange-malformed` (its
   * `data.line` names where reading stopped), `interchange-dtd` and `interchange-too-large` for
   * a file that can't be read; as {@link Document.apply}, after which nothing has changed.
   *
   * @since 0.7.0
   */
  importAnnotations(bytes: Uint8Array, options?: ImportCommentsOptions): Imported {
    this.#notInTransaction("importAnnotations");
    return this.call(() => this.#extracting("doc.importAnnotations()").importAnnotations(bytes, options));
  }

  /**
   * A new document listing the comments, tagged and conforming to PDF/UA-1: a heading per page,
   * then each comment with its number, kind, author, date, status, the text it marks, its note and
   * its replies. By default each page is drawn small beside its comments, with their numbers
   * marked on it; the drawing is a copy of the page, so its text stays text. A page whose fonts
   * the file doesn't embed, or whose content can't be read to its end within the document's
   * limits, is listed without its drawing, which `warnings` says (`summary-page-not-drawn`). This document doesn't change, and the summary is unsaved. Needs a
   * document opened while the text module was loaded.
   *
   * @example
   * ```ts
   * await init({ text: true });
   * const doc = Document.open(bytes);
   * const summary = doc.commentSummary({ font: Font.fromBytes(fontBytes), layout: "list" });
   * const pdf = summary.save();
   * ```
   *
   * @throws {@link LaminaPdfError} `text-module-not-loaded`; `invalid-argument` and
   *   `unknown-option` for options of the wrong shape; `font-not-embedded` for a standard 14 font;
   *   `missing-glyph` for text no font can draw; as {@link Document.outline}.
   *
   * @since 0.6.0
   */
  commentSummary(options: CommentSummaryOptions): Document {
    const raw = this.call(() => commentSummaryOf(this.#doc, options));
    return new Document(raw, this.instance);
  }

  /**
   * The document's text for retrieval and LLMs: Markdown or plain text in reading order, the
   * `laminapdf.extract/1` JSON with a box for every block, or chunks sized for retrieval. Tables
   * drawn with lines come out as tables, and text a reader can't see is left out. Needs a
   * document opened while the extract or text module was loaded.
   *
   * @example
   * ```ts
   * await init({ extract: true });
   * const doc = Document.open(bytes);
   * const markdown = doc.extract({ format: "markdown" });
   * const chunks = doc.extract({ format: "chunks", chunk: { maxTokens: 400 } });
   * ```
   * @returns a string for `"markdown"` and `"text"`, an {@link Extraction} for `"json"`,
   *   {@link Chunk}s for `"chunks"`.
   * @throws {@link LaminaPdfError} `extract-module-not-loaded` for a document opened in the base
   *   module; `page-index-out-of-range`; `unknown-option` (with `didYouMean`) / `invalid-argument`
   *   for bad options; reading errors (`data-pending` for a range document: use `ensure`).
   *
   * @since 0.2.0
   */
  extract<F extends ExtractFormat>(options: ExtractOptions<F>): ExtractResult[F] {
    this.assertLive();
    const doc = this.#doc as WasmDocument & { extract?: (options: ExtractOptions) => string };
    if (typeof doc.extract !== "function") {
      throw packageError(
        "extract-module-not-loaded",
        "doc.extract() needs a document opened while the extract or text module was loaded",
      );
    }
    const extract = doc.extract.bind(doc);
    return parseExtract(
      options.format,
      this.call(() => extract(options)),
    );
  }

  /**
   * An extraction stepped a page at a time, for models the host runs: each step that needs a
   * model's result stops with a `request` (the page and resolution to render), answered with
   * {@link ExtractJob.provide}. {@link extractWithModels} loops one for async models. Needs a
   * document opened while the extract or text module was loaded.
   *
   * @throws {@link LaminaPdfError} as {@link Document.extract}.
   *
   * @since 0.2.0
   */
  extractJob<F extends ExtractFormat>(options: ExtractJobOptions<F>): ExtractJob<F> {
    this.assertLive();
    const doc = this.#doc as WasmDocument & { extractJob?: (options: ExtractJobOptions) => WasmExtractJob };
    if (typeof doc.extractJob !== "function") {
      throw packageError(
        "extract-module-not-loaded",
        "doc.extractJob() needs a document opened while the extract or text module was loaded",
      );
    }
    const extractJob = doc.extractJob.bind(doc);
    return new ExtractJob(
      this.call(() => extractJob(options)),
      options.format,
      this,
      this.instance,
    );
  }

  /**
   * The Info dictionary's text entries (document text). @throws {@link LaminaPdfError} reading errors.
   *
   * @since 0.2.0
   */
  get info(): DocumentInfo {
    return this.call(() => this.#doc.info());
  }

  /**
   * Whether the document says it is tagged (`/MarkInfo /Marked true`); it doesn't check the tree.
   * Needs a document opened while the extract or text module was loaded, as `page.text()` does.
   * @throws {@link LaminaPdfError} `extract-module-not-loaded`; reading errors.
   *
   * @since 0.2.0
   */
  get isTagged(): boolean {
    return this.call(() => this.#extracting("doc.isTagged").isTagged());
  }

  /**
   * The structure tree's top-level elements in reading order, or `undefined` for a document
   * without one. A text run's `mcid` (on {@link PageTextRun}) links it to the element whose
   * `{ type: "content", page, mcid }` kid names it. Needs the extract or text module, as
   * `page.text()` does.
   * @throws {@link LaminaPdfError} `extract-module-not-loaded`; reading errors.
   *
   * @since 0.2.0
   */
  structureTree(): StructureNode[] | undefined {
    return this.call(() => this.#extracting("doc.structureTree()").structureTree());
  }

  /**
   * The document for a reader mode: its blocks in the structure tree's reading order, with
   * headings, list items, quotes, captions and notes, and each figure, formula and table as a
   * crop of its page with its alternate text, never as reflowed text. A document whose tree is
   * missing or can't be trusted (empty, mostly bare spans, too little of the text, or in an order
   * the pages' layout contradicts) comes back with `available: false` and the `reason`. Needs a
   * document opened in the extract module: load it without the text module, since with both
   * loaded documents open in the text module, which leaves reader mode out to keep its size.
   *
   * @example
   * ```ts
   * const reflow = doc.reflow();
   * if (reflow.available) for (const block of reflow.blocks) console.log(block.kind, block.text);
   * ```
   * @throws {@link LaminaPdfError} `extract-module-not-loaded` in the base or text module;
   *   reading errors.
   *
   * @since 0.2.0
   */
  reflow(): Reflow {
    this.assertLive();
    const doc = this.#doc as WasmDocument & { reflow?: () => string };
    if (typeof doc.reflow !== "function") {
      throw packageError(
        "extract-module-not-loaded",
        "doc.reflow() needs a document opened in the extract module: with the text module loaded too, documents open in the text module, which leaves reader mode out",
      );
    }
    const reflow = doc.reflow.bind(doc);
    return JSON.parse(this.call(() => reflow())) as Reflow;
  }

  /** The IDs of the pages at `pages` (0-based indexes), which the page mark edits name. */
  #pageIds(pages: readonly number[]): string[] {
    return pages.map((index) => this.pageInfo(index).id);
  }

  /** The document as the extract module made it, or `extract-module-not-loaded` naming `what`. */
  #extracting(what: string): ExtractWasmDocument {
    const doc = this.#doc as Partial<ExtractWasmDocument>;
    if (typeof doc.structureTree !== "function" || typeof doc.isTagged !== "function") {
      throw packageError(
        "extract-module-not-loaded",
        `${what} needs a document opened while the extract or text module was loaded`,
      );
    }
    return doc as ExtractWasmDocument;
  }

  /**
   * Every warning so far (build warnings first), each a {@link LaminaPdfWarning}.
   *
   * @since 0.2.0
   */
  get warnings(): readonly LaminaPdfWarning[] {
    return this.call(() => {
      const cursor = this.#doc.warnings();
      try {
        const out: LaminaPdfWarning[] = [];
        for (;;) {
          const batch = cursor.nextBatch(WARNING_BATCH) as LaminaPdfWarning[];
          if (batch.length === 0) return out;
          out.push(...batch);
        }
      } finally {
        cursor.free();
      }
    });
  }

  /**
   * Whether the file is encrypted: it opened with its password, or the empty one. A save keeps
   * the protection (an incremental save encrypts what it appends under the file's key) unless
   * {@link Document.removeEncryption} or `removeEncryption: true` drops it, which needs the
   * permissions password ({@link Document.authenticateOwner}) for a file opened with an open
   * password that restricts anything.
   *
   * @since 0.2.0
   */
  get isEncrypted(): boolean {
    return this.call(() => this.#doc.isEncrypted());
  }

  /**
   * Whether there are changes no save has written yet.
   *
   * @since 0.2.0
   */
  get hasUnsavedChanges(): boolean {
    return this.call(() => this.#doc.hasUnsavedChanges());
  }

  /**
   * Applies `ops` in order as one transaction: all of them, or none.
   *
   * @returns the pages the edit touched.
   * @throws {@link LaminaPdfError} `unknown-option` / `invalid-argument` for a value that isn't an op
   *   (in the base module, also `editContent`, `editText` and `stripHiddenContent`, which need the
   *   extract or text module; a `sanitise` op naming `"hidden-content"` there keeps hidden content and
   *   warns `hidden-content-kept`); the first failing op's error (`unknown-page`, …), with nothing
   *   applied.
   *
   * @since 0.2.0
   */
  apply(ops: readonly Op[]): Edited {
    this.#notInTransaction("apply");
    // The base module's op type leaves out `editContent`, `editText` and `stripHiddenContent`, which only the
    // extract and text modules apply; the base module refuses them as unknown ops. A raw `sanitise` naming
    // `hidden-content` there applies, keeps hidden content and warns `hidden-content-kept`.
    return this.call(() => this.#doc.apply(ops as BaseOp[]));
  }

  /**
   * Applies an op log (`{ v: 1, ops }`, as JSON text or an object) as one transaction.
   *
   * @throws {@link LaminaPdfError} `invalid-op-log`, `unsupported-version`; as {@link Document.apply}.
   *
   * @since 0.2.0
   */
  applyLog(log: string | OpLog): Edited {
    this.#notInTransaction("applyLog");
    const json = typeof log === "string" ? log : JSON.stringify(log);
    return this.call(() => this.#doc.applyLog(json));
  }

  /**
   * Runs `edit` with a transaction handle and applies what it collected as one transaction,
   * undone and redone as one step. When `edit` throws, nothing is applied and the error
   * propagates. The ops are applied when `edit` returns: reads inside `edit` see the document
   * before the transaction.
   *
   * @param edit - collects ops on `tx`; synchronous only (a callback returning a promise is
   *   refused with `invalid-argument` and nothing is applied).
   * @returns what `edit` returned.
   * @throws {@link LaminaPdfError} `nested-transaction` when called (or when `apply`, `undo`, `redo`,
   *   `save`… are called) inside a `transact` of the same document; `invalid-argument` for an
   *   async callback; as {@link Document.apply}.
   * @example
   * ```ts
   * doc.transact((tx) => {
   *   tx.setInfo({ title: "Report" });
   *   tx.rotatePage(doc.page(0).id, 90);
   * });
   * ```
   *
   * @since 0.2.0
   */
  transact<T>(edit: (tx: Transaction) => T): T {
    this.assertLive();
    this.#notInTransaction("transact");
    this.#transacting = true;
    const tx = new Transaction(extractsText(this.#doc));
    let result: T;
    try {
      result = edit(tx);
    } finally {
      this.#transacting = false;
      tx.close();
    }
    if (isThenable(result)) {
      // The ops of an async callback would be applied before its awaits finish: refuse it.
      throw packageError("invalid-argument", "transact takes a synchronous callback; it returned a promise", {
        data: { argument: "edit", detail: "the callback returned a promise; nothing was applied" },
      });
    }
    if (tx.ops.length > 0) this.apply(tx.ops);
    return result;
  }

  /** Throws `nested-transaction` while a `transact` callback of this document runs. */
  #notInTransaction(call: string): void {
    if (this.#transacting) {
      throw packageError("nested-transaction", `${call} was called inside a transaction of the same document`);
    }
  }

  /**
   * The document's metadata (title, authors, subject, keywords, creator and producer tools,
   * dates), read from its Info dictionary and its XMP metadata together, with the fields where
   * they disagree and the PDF/A and PDF/UA levels it claims.
   *
   * @throws {@link LaminaPdfError} reading errors.
   *
   * @since 0.2.0
   */
  metadata(): DocumentMetadata {
    return this.call(() => this.#doc.metadata());
  }

  /**
   * Edits the document's metadata in one transaction, writing its Info dictionary and its XMP
   * metadata together (`setMetadata`). A document without XMP metadata gets it.
   *
   * @param patch - the fields to set (a value) or remove (`null`); authors are a list.
   * @param options - `at`: the modification date to record (a PDF date, from your clock);
   *   `replaceMalformed`: replace XMP metadata that can't be read, losing what it held.
   * @throws {@link LaminaPdfError} `malformed-xmp` when the XMP metadata can't be read and
   *   `replaceMalformed` isn't set; as {@link Document.apply}.
   *
   * @since 0.2.0
   */
  setMetadata(patch: MetadataPatch, options?: MetadataEditOptions): Edited {
    return this.apply([setMetadataOp(patch, options)]);
  }

  /**
   * Changes how the document opens, in one transaction (`setInitialView`): the page and zoom, the
   * panel, the page layout and the window preferences. What the patch leaves out stays as it is;
   * a value newer than the file raises its PDF version.
   *
   * @throws {@link LaminaPdfError} `open-action-not-destination` when `open` would replace an
   *   open action that runs a script or another action; as {@link Document.apply}.
   *
   * @since 0.3.0
   */
  setInitialView(patch: InitialViewPatch): Edited {
    return this.apply([setInitialViewOp(patch)]);
  }

  /**
   * Inserts a contents page made from the bookmarks, in one transaction (one undo step). It lists
   * the bookmarks that go to a page, one or two levels deep, each with the label its page shows
   * once the contents page is in and a link to that page. Bookmarks that open a web address, or
   * go nowhere, are left out. Needs the text module loaded, which lays the page out; the document
   * itself can be open in any module.
   *
   * @example
   * ```ts
   * await init({ text: true });
   * const doc = Document.open(bytes);
   * doc.createContentsPage({ font: Font.fromBytes(fontBytes), bookmark: true });
   * ```
   * @param options - where it goes (`at`, before the first page by default), how many levels it
   *   lists (`levels`, 1 or 2), its heading (`title`), whether a bookmark for it goes first in the
   *   outline (`bookmark`), its font and fallbacks, and the entries' size in points (`size`).
   * @throws {@link LaminaPdfError} `text-module-not-loaded` when the text module isn't loaded;
   *   `no-bookmarks` when no bookmark goes to a page; `font-not-embedded` for the default
   *   font on a file that claims PDF/A or PDF/UA-1; `missing-glyph` for a title no font can draw;
   *   as {@link Document.apply}.
   *
   * @since 0.5.0
   */
  createContentsPage(options: ContentsPageOptions = {}): Edited {
    this.#notInTransaction("createContentsPage");
    const { font, fallbacks, ...placement } = options;
    const listing = this.contentsListing(placement);
    const page = layOutContentsPage(listing, { ...(font ? { font } : {}), ...(fallbacks ? { fallbacks } : {}) });
    return this.insertContentsPage(placement, page);
  }

  /**
   * What a contents page made with `options` lists, without making it: each bookmark that goes to
   * a page, with its level, title and the label its page will show. Works in every module; lay the
   * page out with {@link layOutContentsPage} (text module), then insert it with
   * {@link Document.insertContentsPage}, which is what {@link Document.createContentsPage} does.
   *
   * @throws {@link LaminaPdfError} `no-bookmarks` when no bookmark goes to a page; `unknown-page`
   *   for an `at` that names no page; reading errors.
   *
   * @since 0.5.0
   */
  contentsListing(options: ContentsPlacement = {}): ContentsListing {
    const json = this.call(() => this.#doc.contentsListing(options));
    return parseListing(json);
  }

  /**
   * Inserts `page`, laid out from the listing `options` gives, in one transaction (one undo step):
   * its pages where `options.at` says, a link over each entry to its bookmark's place, and with
   * `options.bookmark` a bookmark for it first in the outline.
   *
   * @throws {@link LaminaPdfError} `document-changed` when the document no longer gives the listing
   *   `page` was laid out from (its bookmarks, labels or pages changed since); as
   *   {@link Document.apply}.
   *
   * @since 0.5.0
   */
  insertContentsPage(options: ContentsPlacement, page: ContentsPage): Edited {
    this.#notInTransaction("insertContentsPage");
    return this.call(() => this.#doc.insertContentsPage(options, page));
  }

  /**
   * Protects the document with a password and limits when it is next saved (`setEncryption`): AES-256,
   * the standard security handler at revision 6. `user` is the password that opens the file;
   * `owner`, the permissions password, lifts the limits in `permissions` (left empty, the save
   * makes one and reports it in `report.generatedOwnerPassword`: show it once, since nothing else
   * can lift the limits). The save writes the whole file again, so it drops every earlier
   * revision, and the passwords never reach a log, an error or a file.
   *
   * ```ts
   * doc.setEncryption({ user: "open sesame", owner: "owner secret", permissions: { copy: false } });
   * const protectedBytes = doc.save();
   * ```
   *
   * @throws {@link LaminaPdfError} `encryption-no-password` with neither password;
   *   `encryption-pdfa-conflict` when the file claims PDF/A, which forbids encryption; as
   *   {@link Document.apply}. A save of the protected file can also refuse with
   *   `would-invalidate-signatures` on a signed file.
   *
   * @since 0.7.0
   */
  setEncryption(options: EncryptionOptions): Edited {
    return this.apply([setEncryptionOp(options)]);
  }

  /**
   * Removes the document's protection when it is next saved (`removeEncryption`): the save writes the
   * whole file again in plain text, with no encryption and none of its earlier revisions. Only whoever
   * may change the protection can ask: a file opened with its permissions (owner) password, or with an
   * open password that allows everything. Otherwise give the permissions password first with
   * {@link Document.authenticateOwner}.
   *
   * ```ts
   * doc.authenticateOwner(permissionsPassword);
   * doc.removeEncryption();
   * const plainBytes = doc.save();
   * ```
   *
   * @throws {@link LaminaPdfError} `owner-password-required` when the file was opened with a password
   *   that restricts it; `not-encrypted` for a file that isn't encrypted; as {@link Document.apply}. A
   *   save can also refuse with `would-invalidate-signatures` on a signed file.
   *
   * @since 0.7.0
   */
  removeEncryption(): Edited {
    return this.apply([removeEncryptionOp()]);
  }

  /**
   * Removes what the document holds beyond its visible pages (`sanitise`): every category by default,
   * or those named: `"metadata"` (Info, XMP, metadata streams, application data, modification dates,
   * thumbnails), `"attachments"` (embedded files, file attachment comments), `"active-content"`
   * (scripts, actions that run on their own, launch, submit or leave the file, and XFA),
   * `"annotations"` (comments and markup; links, form fields and unapplied redactions stay) and
   * `"hidden-content"` (layers that are off, content outside the page, and white, tiny or covered
   * text; invisible text, which a scan's OCR layer is drawn in, stays). `"history"` always runs: the
   * next save rewrites the whole file, so no earlier revision or orphaned object survives. Form values
   * stay. Hidden content needs a document opened while the extract or text module was loaded: in the
   * base module the default leaves it out and the report says it was kept. The returned
   * {@link Edited}'s `sanitised` lists every item removed by its object number, and `hiddenKept` what
   * hidden content stayed and why. Each category is also an op of its own for {@link Document.apply}:
   * `{ op: "stripMetadata", args: {} }`, `stripAttachments`, `stripActiveContent`,
   * `stripAnnotations` and `stripHiddenContent`.
   *
   * One undo puts back what it removed. A sanitise that found nothing to remove leaves no step to
   * undo, but still asks the next save to rewrite the file ({@link Document.rewriteRequested});
   * {@link Document.cancelRewrite} drops that.
   *
   * ```ts
   * const { sanitised } = doc.sanitise();
   * console.log(`${sanitised?.metadata.length} metadata items removed`);
   * const clean = doc.save();
   * ```
   *
   * @throws {@link LaminaPdfError} `extract-module-not-loaded` when `"hidden-content"` is named in
   *   the base module; `sanitise-incomplete` when the check after the removals still finds something; `sanitise-limit` when the file is too large or too deeply nested to sanitise
   *   within the limits (nothing is removed either way); as {@link Document.apply}. A save of a
   *   signed file refuses with `would-invalidate-signatures` unless signatures may be invalidated.
   *
   * @since 0.7.0
   */
  sanitise(categories?: readonly SanitiseCategory[]): Edited {
    return this.apply([sanitiseOp(categories, extractsText(this.#doc))]);
  }

  /**
   * What {@link Document.sanitise} of `categories` would remove, with nothing removed: the
   * {@link SanitiseReport} applying it now gives, item by item, while the document keeps no change,
   * no step to undo and no rewrite request ({@link Document.rewriteRequested} stays as it was). Use it
   * to show what a file holds before the person chooses what goes. The categories default as
   * `sanitise`'s do.
   *
   * ```ts
   * const found = doc.previewSanitise(["metadata", "attachments"]);
   * console.log(`${found.metadata.length + found.attachments.length} items found`);
   * ```
   *
   * @throws {@link LaminaPdfError} as {@link Document.sanitise}.
   *
   * @since 0.9.0
   */
  previewSanitise(categories?: readonly SanitiseCategory[]): SanitiseReport {
    const op = sanitiseOp(categories, extractsText(this.#doc)) as { args: { categories: SanitiseCategory[] } };
    return this.call(() => this.#doc.previewSanitise(op.args.categories));
  }

  /**
   * Checks `password` as the file's permissions (owner) password, so its protection may be removed
   * ({@link Document.removeEncryption}) or changed ({@link Document.setEncryption}) after it was opened
   * with its open password. The password is not kept, and nothing changes when it is wrong.
   *
   * As {@link Document.open}, the password is tried as given and then, after `wrong-password`, in
   * its NFKC form when that differs. The engine overwrites its own copy when done; JavaScript
   * strings can't be wiped, so the string passed here, its NFKC form and any copy a worker
   * receives stay in memory until collected.
   *
   * @throws {@link LaminaPdfError} `wrong-password` when it isn't the permissions password (an open
   *   password that isn't also the permissions password included); `invalid-structure` when the
   *   file's owner entry unwraps another key (a crafted file); `not-encrypted` for a file that
   *   isn't encrypted; `nested-transaction` inside a transaction.
   *
   * @since 0.7.0
   */
  authenticateOwner(password: string): void {
    const attempts = passwordAttempts({ password });
    for (const [attempt, { password: tried }] of attempts.entries()) {
      try {
        this.call(() => this.#doc.authenticateOwner(tried as string));
        return;
      } catch (e) {
        if (!tryNext(e, attempt, attempts.length)) throw e;
      }
    }
  }

  /**
   * The file's encryption: handler, revision, ciphers, key length, what `/P` permits and which
   * password opened it; `undefined` for a file that isn't encrypted. Never a key.
   *
   * @since 0.7.0
   */
  encryptionInfo(): EncryptionInfo | undefined {
    return this.call(() => this.#doc.encryptionInfo());
  }

  /**
   * Phase one of signing: for the `sign` op pending on the document (apply one with
   * {@link Document.apply}), makes the signing revision, hashes it and returns what the signer
   * must sign. `certificates` are DER, the signer's own first, then the chain it holds. The key
   * never reaches the library: hash `toBeSigned` with `digestAlgorithm` and sign it with
   * WebCrypto, a card or a service, then hand the answer to {@link Document.finishSignature}.
   * A repaired file is rewritten first and the signature goes on top as an incremental
   * revision. One preparation waits at a time; a new one replaces it. The document must not
   * change before {@link Document.finishSignature}: an edit, a save, an undo or a redo makes it
   * fail with `sign-document-changed`.
   *
   * @example
   * ```ts
   * doc.apply([{ op: "sign", args: { target: { kind: "field", field }, params: { claimedTime } } }]);
   * const p = doc.prepareSignature([certificate]);
   * const raw = await crypto.subtle.sign({ name: "ECDSA", hash: "SHA-256" }, key, p.toBeSigned);
   * const signed = doc.finishSignature(new Uint8Array(raw));
   * ```
   *
   * @throws {@link LaminaPdfError} `invalid-op` with no `sign` op pending; `sign-key-unsupported`;
   *   `would-invalidate-signatures` when the file's certification or locks forbid the signature;
   *   the save's errors.
   *
   * @since 0.7.0
   */
  prepareSignature(certificates: readonly Uint8Array[]): PreparedSignature {
    this.#notInTransaction("prepareSignature");
    const prepared = this.call(() => this.#doc.prepareSignature([...certificates]));
    this.#prepared?.free();
    this.#prepared = prepared;
    return this.call(() => ({
      toBeSigned: prepared.toBeSigned(),
      digestAlgorithm: prepared.digestAlgorithm(),
      algorithm: prepared.algorithm(),
      capacity: prepared.capacity(),
    }));
  }

  /**
   * Phase two of signing: builds the signature around `signature`, which the signer made of
   * {@link PreparedSignature.toBeSigned} (ECDSA as DER or as the raw `r` and `s` that WebCrypto
   * returns; RSA as it is), writes it into the file and returns the signed file. It becomes the
   * document's saved file, and signing, a barrier, clears the undo history. The preparation is
   * spent whether or not this succeeds.
   *
   * @throws {@link LaminaPdfError} `sign-document-changed` when the document changed since
   *   {@link Document.prepareSignature}; `sign-placeholder-too-small` (`data.needed` is the
   *   `reserve` to prepare again with); `sign-signer-failed` for a signature of the wrong shape;
   *   `invalid-argument` with nothing prepared.
   *
   * @since 0.7.0
   */
  finishSignature(signature: Uint8Array): Uint8Array<ArrayBuffer> {
    this.#notInTransaction("finishSignature");
    const prepared = this.#prepared;
    this.#prepared = undefined;
    if (prepared === undefined) {
      throw packageError("invalid-argument", "finishSignature needs prepareSignature first");
    }
    try {
      return this.call(() => this.#doc.finishSignature(prepared, signature));
    } finally {
      prepared.free();
    }
  }

  /**
   * The signature values {@link Document.validateSignatures} will want checked, in order: each
   * signature's own and each link of each certificate chain. Verify them (with
   * {@link verifySignatureChecks}, which uses WebCrypto: the WebAssembly modules carry no curve or RSA
   * code, and WebCrypto answers asynchronously) and pass the answers to
   * {@link Document.validateSignatures} with the same `options`. The list depends on the document and
   * the options, never on an answer. Needs a document opened while the extract or text module was
   * loaded.
   *
   * @throws {@link LaminaPdfError} `invalid-argument` for malformed options, and as {@link Document.outline}.
   *
   * @since 0.7.0
   */
  signatureChecks(options: ValidateOptions): SignatureCheck[] {
    return this.call(() => this.#extracting("doc.signatureChecks()").signatureChecks(options));
  }

  /**
   * Validates every signature of the file as it was opened or last saved (an edit pending in the
   * document is not part of what a signature covers): one {@link SignatureReport} per signature, oldest first by where
   * each signature's bytes end (the order of the revisions, not of the form's field tree). Intact, valid, trusted, how much of the file it covers and when it was made are
   * separate answers. A malformed, tampered or unsupported signature is reported as that, never as valid, and
   * trust is never assumed: with no `anchors` in `options`, no signature is `trusted`. What
   * changed after a signature is classified in `modifications` ({@link Document.diffRevisions} lists each
   * change): `none`, `permittedLtv` (validation data, timestamps and the document's metadata), `formFill`, `annotations`, or `other`
   * with its `findings`; a file the analysis cannot read or bound is `other`, never `none`.
   *
   * Limits: at most 512 signatures are read: the oldest 511 and the newest by revision, which covers the whole
   * file (the ones between are listed with `integrity` `notChecked` and the reason
   * `too-many-signatures`; "newest" is by where a signature's bytes end). At most 32 OCSP
   * responses and 32 CRLs, within 16 MiB, are read from `options`, all of them before any from the
   * file's own DSS (32 of each, 16 MiB), each with a budget of work of its own; a CRL's list is
   * walked entry by entry within it.
   * Items that are not valid responses take no room and are reported as unread. Revocation data
   * left out never clears a certificate: only a revocation counts then. When data is left out or
   * unread, or the file's cross-reference data was repaired, each report's `warnings` say so. A file
   * with hundreds of signatures takes seconds.
   *
   * `verified` holds the answers to {@link Document.signatureChecks} for the same `options`, each
   * with its check's fingerprint ({@link verifySignatureChecks} makes them); answers that are not
   * exactly those of the checks listed are refused with `invalid-argument`. They are your own
   * word: a page that lies about them can make any signature valid. Nothing is fetched and no
   * clock is read.
   *
   * @example
   * ```ts
   * const options = { now: Math.floor(Date.now() / 1000), anchors: [{ source: "added by me", certificate }] };
   * const verified = await verifySignatureChecks(doc.signatureChecks(options));
   * for (const report of doc.validateSignatures(options, verified)) {
   *   console.log(report.fieldName, report.valid, report.trust.status);
   * }
   * ```
   *
   * @param verified - one answer per check, in order.
   * @throws {@link LaminaPdfError} `invalid-argument` for malformed options or answers, and as
   *   {@link Document.outline}.
   *
   * @since 0.7.0
   */
  validateSignatures(options: ValidateOptions, verified: readonly SignatureAnswer[]): SignatureReport[] {
    const reports = this.call(() =>
      this.#extracting("doc.validateSignatures()").validateSignatures(options, [...verified]),
    );
    return reports.map(({ signer, ...rest }) => (signer === undefined ? rest : { ...rest, signer: withBytes(signer) }));
  }

  /**
   * What changed after the signature in field `field` (`f12.0`, from {@link SignatureReport.field}), each change
   * classified: allowed (`/DSS` data and document timestamps at every certification level, a form fill, a
   * signature, an annotation, within the certification and locks) or not, with its `reason`, a plain-words
   * `description` and, for a published attack, its `pattern` (a hint where the class is allowed, a verdict only with `modifications` `other`). It is the list behind
   * {@link SignatureReport.modifications}; it reads the file alone (no answers to check, no clock). Empty
   * when nothing follows the signed bytes.
   *
   * @throws {@link LaminaPdfError} `invalid-op` for a field with no signature, `invalid-argument` for a
   *   field that is not an ID, and as {@link Document.outline}.
   *
   * @since 0.7.0
   */
  diffRevisions(field: string): RevisionChange[] {
    return this.call(() => this.#extracting("doc.diffRevisions()").diffRevisions(field));
  }

  /**
   * The file as it stood when the signature in field `field` was made: the bytes it covers, opened as a
   * document of its own (for "Open signed version" and the compare view). Nothing about it is checked.
   *
   * @throws {@link LaminaPdfError} `invalid-op` for a field with no signature or one with no byte range,
   *   and as {@link Document.diffRevisions}.
   *
   * @since 0.7.0
   */
  signatureRevision(field: string, options?: OpenOptions): Document {
    const bytes = this.call(() => this.#extracting("doc.signatureRevision()").signatureRevision(field));
    return Document.open(bytes, options);
  }

  /**
   * Who signed the signature in field `field` (`f12.0`, from {@link SignatureReport.field}): the signer's
   * certificate and the chain behind it, for a certificate viewer. `options` and `verified` are those of
   * {@link Document.validateSignatures}.
   *
   * @throws {@link LaminaPdfError} `invalid-op` for a field with no signature, `signature-malformed`
   *   when its certificate cannot be read, `invalid-argument`, and as {@link Document.outline}.
   *
   * @since 0.7.0
   */
  signatureSigner(field: string, options: ValidateOptions, verified: readonly SignatureAnswer[]): SignatureSigner {
    return withBytes(
      this.call(() => this.#extracting("doc.signatureSigner()").signatureSigner(field, options, [...verified])),
    );
  }

  /**
   * Whether a {@link Document.setEncryption} waits for the next save.
   *
   * @since 0.7.0
   */
  hasPendingEncryption(): boolean {
    return this.call(() => this.#doc.hasPendingEncryption());
  }

  /**
   * Whether a {@link Document.removeEncryption} waits for the next save.
   *
   * @since 0.7.0
   */
  removesEncryption(): boolean {
    return this.call(() => this.#doc.removesEncryption());
  }

  /**
   * Whether a {@link Document.sanitise} that found nothing to remove waits for the next save to
   * rewrite the file whole (so its earlier revisions go). Such a sanitise leaves no step to undo:
   * {@link Document.cancelRewrite} drops the request.
   *
   * @since 0.7.0
   */
  rewriteRequested(): boolean {
    return this.call(() => this.#doc.rewriteRequested());
  }

  /**
   * Drops the full rewrite a {@link Document.sanitise} that found nothing asked for (the person
   * cancelled before saving). The other unsaved edits stay as they were.
   *
   * @throws {@link LaminaPdfError} `nested-transaction` inside {@link Document.transact}.
   *
   * @since 0.7.0
   */
  cancelRewrite(): void {
    this.call(() => this.#doc.cancelRewrite());
  }

  /**
   * Drops a {@link Document.setEncryption} or {@link Document.removeEncryption} waiting for the
   * next save (the person cancelled, or undid it, before saving): neither is undone by
   * {@link Document.undo}, since both are barriers. The other unsaved edits stay as they were. The
   * engine overwrites the passwords it held; the strings given to `setEncryption` stay in memory
   * until collected.
   *
   * ```ts
   * doc.setEncryption({ user: openPassword });
   * doc.cancelEncryption();
   * console.log(doc.hasPendingEncryption()); // false
   * ```
   *
   * @throws {@link LaminaPdfError} `nested-transaction` inside {@link Document.transact}.
   *
   * @since 0.9.0
   */
  cancelEncryption(): void {
    this.call(() => this.#doc.cancelEncryption());
  }

  /**
   * Replaces the document's page labels, the names viewers show for pages ("iv", "A-3"), in one
   * transaction (`setPageLabels`). Each range names its first page by ID and labels the pages up
   * to the next range; the first must be on the first page, the rest follow in page order. No
   * ranges remove the labels. The new labels are in `doc.pages[i].label`.
   *
   * ```ts
   * const [cover, contents, body] = doc.pages;
   * doc.setPageLabels([
   *   { page: cover.id, prefix: "Cover" },
   *   { page: contents.id, style: "lowerRoman" },
   *   { page: body.id, style: "decimal" },
   * ]);
   * ```
   *
   * @throws {@link LaminaPdfError} `invalid-label-ranges` when the ranges break a rule (its
   *   `data.what` says which); `unknown-page` for a page this document doesn't have; as
   *   {@link Document.apply}.
   *
   * @since 0.3.0
   */
  setPageLabels(ranges: readonly PageLabelRange[]): Edited {
    return this.apply([setPageLabelsOp(ranges)]);
  }

  /**
   * Removes metadata fields from the Info dictionary and the XMP metadata (`removeMetadata`).
   * The file's earlier revisions keep the old values until a full rewrite
   * (`save({ mode: "fullRewrite" })`); the result's `stillInEarlierRevisions` says when.
   *
   * @throws {@link LaminaPdfError} as {@link Document.setMetadata}.
   *
   * @since 0.2.0
   */
  removeMetadata(keys: readonly MetadataKey[], options?: MetadataRemoveOptions): Edited {
    return this.apply([removeMetadataOp(keys, options)]);
  }

  /**
   * The document's XMP metadata as text, with the edits made so far: `status` (`absent`,
   * `parsed`, or `malformed` for metadata that can't be read), the packet's `xml`, and `pdfa`, the
   * PDF/A level it claims.
   *
   * @throws {@link LaminaPdfError} reading errors.
   *
   * @since 0.3.0
   */
  xmpPacket(): XmpText {
    return this.call(() => this.#doc.xmpPacket());
  }

  /**
   * Sets any XMP property in one transaction (`setXmpProperty`): text, a URI, a number, a
   * boolean, a date, a language alternative, or a list. A document without XMP metadata gets it.
   * A property the Info dictionary mirrors (`dc:title`, `pdf:Producer`, …) is written to both, as
   * {@link Document.setMetadata} writes it. In a PDF/A file, a property PDF/A doesn't predefine is
   * declared in the metadata's extension schemas, so the file keeps its claim; the result's
   * `declared` lists them.
   *
   * @param namespace - the property's namespace URI (`https://example.com/ns/review/1.0/`).
   * @param prefix - the prefix to write the namespace with when the metadata has none for it.
   * @param name - the property's local name.
   * @param value - the value, tagged with its type: `{ type: "integer", value: 3 }`.
   * @param options - `replaceMalformed`, as {@link Document.setMetadata}.
   * @throws {@link LaminaPdfError} `invalid-xmp-property` when the name or value can't be
   *   written; `xmp-claim-read-only` for the PDF/A or PDF/UA identification; `malformed-xmp`; as
   *   {@link Document.apply}.
   *
   * @since 0.3.0
   */
  setXmpProperty(namespace: string, prefix: string, name: string, value: XmpValue, options?: XmpEditOptions): Edited {
    return this.apply([setXmpPropertyOp(namespace, prefix, name, value, options)]);
  }

  /**
   * Removes an XMP property (`removeXmpProperty`), from the Info dictionary too when it mirrors
   * it. The file's earlier revisions keep the old value until a full rewrite; the result's
   * `stillInEarlierRevisions` says when.
   *
   * @throws {@link LaminaPdfError} as {@link Document.setXmpProperty}.
   *
   * @since 0.3.0
   */
  removeXmpProperty(namespace: string, name: string, options?: XmpEditOptions): Edited {
    return this.apply([removeXmpPropertyOp(namespace, name, options)]);
  }

  /**
   * Replaces the whole XMP packet with `xml` (`replaceXmpPacket`), for what the property edits
   * can't write: structures, qualifiers, comments. The packet is read first; the Info
   * dictionary's mirrored entries follow it, and in a PDF/A file its custom properties are
   * declared (`declared` in the result).
   *
   * @throws {@link LaminaPdfError} `invalid-xmp-packet` (with `reason` and `offset`) when it
   *   doesn't parse; `xmp-claim-read-only` when it changes the PDF/A or PDF/UA identification; as
   *   {@link Document.apply}.
   *
   * @since 0.3.0
   */
  replaceXmpPacket(xml: string): Edited {
    return this.apply([replaceXmpPacketOp(xml)]);
  }

  /**
   * Removes the file's PDF/A claim, its PDF/UA claim, or both, from its XMP metadata, in one
   * transaction (`removeConformanceClaims`): what to do when edits broke a claim and the file
   * should no longer make it. It is the only edit that may remove these claims; the XMP edits
   * refuse them with `xmp-claim-read-only`. A claim the file doesn't make is left alone. The
   * file's earlier revisions keep the old claim until a full rewrite.
   *
   * @example
   * ```ts
   * const broken = doc.plan().conformanceWarnings;
   * if (broken.length > 0) {
   *   doc.removeConformanceClaims({ pdfa: true, pdfua: true });
   * }
   * ```
   *
   * @param claims - `pdfa` and `pdfua`: the claims to remove; at least one must be `true`.
   * @throws {@link LaminaPdfError} `invalid-op` when neither is `true`; `malformed-xmp` when the
   *   metadata can't be read; as {@link Document.apply}.
   *
   * @since 0.6.0
   */
  removeConformanceClaims(claims: ClaimsToRemove): Edited {
    return this.apply([removeConformanceClaimsOp(claims)]);
  }

  /**
   * Every file the document carries, each once with what holds it: the document's list (what
   * viewers show), the document, a page or an annotation it is associated with (`/AF`, as a
   * PDF/A-3 e-invoice's XML is), and paperclip annotations. Works in every module.
   *
   * @example
   * ```ts
   * for (const file of doc.attachments()) {
   *   console.log(file.name, file.size, file.relationship);
   * }
   * ```
   * @throws {@link LaminaPdfError} reading errors.
   *
   * @since 0.6.0
   */
  attachments(): DocumentAttachment[] {
    return this.call(() => this.#doc.attachments());
  }

  /**
   * The bytes of the attached file `id`, exactly as attached, and how they compare with the
   * checksum the file states. Lamina PDF never opens an attached file: saving it is yours. The
   * size is checked against the document's limits first, so a file too large for the device is
   * refused without being read.
   *
   * @throws {@link LaminaPdfError} `unknown-attachment` for an attachment the document doesn't
   *   hold, or whose bytes aren't in it; `limit-exceeded` for a file over the decode limit.
   *
   * @since 0.6.0
   */
  attachmentBytes(id: string): AttachmentFile {
    return this.call(() => this.#doc.attachmentBytes(id));
  }

  /**
   * The portfolio the document is (`/Collection`): its columns, sort, view and files with their
   * values; `undefined` for a document that isn't one.
   *
   * @throws {@link LaminaPdfError} reading errors.
   *
   * @since 0.6.0
   */
  collection(): Collection | undefined {
    return this.call(() => this.#doc.collection());
  }

  /**
   * The largest file, in bytes, the document can read back out, and so attach: its
   * `maxStreamDecoded` limit (64 MB by default). A larger file to attach is refused with
   * `attachment-too-large`, and a larger attached file with `limit-exceeded` when it is read.
   *
   * @since 0.6.0
   */
  attachmentLimit(): number {
    return this.call(() => this.#doc.attachmentLimit());
  }

  /**
   * The edit that attaches `bytes` as `name`, of type `mime` (such as `"text/xml"`), with
   * `options`: the bytes are kept for the session and the op names them by their SHA-256. Unlike
   * the module's other `*Op` functions it is a method, since it keeps the bytes in this document.
   * {@link Document.attachFile} applies it; apply it yourself to attach a file in a transaction.
   * Keeping the bytes changes nothing to save or undo.
   *
   * @since 0.6.0
   */
  attachFileOp(
    name: string,
    bytes: Uint8Array | ArrayBuffer,
    mime: string,
    options: AttachFileOptions = {},
  ): AttachFileOp {
    return { name, file: this.addBlob(bytes), mime, ...options };
  }

  /**
   * Attaches `bytes` as `name`, of type `mime`, in one transaction (`attachFile`): an embedded
   * file with its size, the dates given and an MD5 checksum, listed in the document's
   * attachments and, with `options.attachTo`, associated with the document, a page or an
   * annotation. The result's `createdAttachments` has its ID. On a file that claims PDF/A-1 or
   * PDF/A-2, {@link Document.plan} warns `pdfa-attachment-forbidden`; on PDF/A-3,
   * `pdfa-attachment-incomplete` without `attachTo`, `modified` or a MIME type.
   *
   * @example
   * ```ts
   * doc.attachFile("factur-x.xml", xml, "text/xml", {
   *   attachTo: "document",
   *   relationship: "alternative",
   *   modified: "D:20261117090000Z",
   * });
   * ```
   * @throws {@link LaminaPdfError} `invalid-op` for an empty name; `attachment-too-large` for a
   *   file over {@link Document.attachmentLimit}; `unknown-page` or `unknown-annotation` for a
   *   target the document lacks; as {@link Document.apply}.
   *
   * @since 0.6.0
   */
  attachFile(name: string, bytes: Uint8Array | ArrayBuffer, mime: string, options: AttachFileOptions = {}): Edited {
    this.#notInTransaction("attachFile");
    const op = this.attachFileOp(name, bytes, mime, options);
    return this.apply([{ op: "attachFile", args: op } as Op]);
  }

  /**
   * Changes an attachment's name, description, MIME type or relationship, in one transaction
   * (`updateAttachment`). Its bytes and dates stay as they are.
   *
   * @throws {@link LaminaPdfError} `unknown-attachment`; `invalid-op` for an empty name; as
   *   {@link Document.apply}.
   *
   * @since 0.6.0
   */
  updateAttachment(id: string, patch: AttachmentPatch): Edited {
    return this.apply([updateAttachmentOp(id, patch)]);
  }

  /**
   * Deletes an attachment, in one transaction (`deleteAttachment`): it leaves the document's list
   * and every `/AF` array. A paperclip annotation that holds the same file keeps it, and the
   * result's warnings say so (`attachment-still-held`). An incremental save keeps the file in the
   * earlier revision (`stillInEarlierRevisions`) until a full rewrite.
   *
   * @throws {@link LaminaPdfError} `unknown-attachment`; as {@link Document.apply}.
   *
   * @since 0.6.0
   */
  deleteAttachment(id: string): Edited {
    return this.apply([deleteAttachmentOp(id)]);
  }

  /**
   * Inserts `count` blank pages of `size` at `at`, in one transaction (`insertBlankPages`). Each
   * new page gets a new ID, listed in the result's `pageOrder`; in a document with page labels
   * the new pages continue the label range they land in.
   *
   * @param at - `"start"`, `"end"`, or `{ before: id }` / `{ after: id }` of a page.
   * @param count - how many pages; 0 changes nothing.
   * @param size - their size in points (`{ width: 612, height: 792 }` is US Letter).
   * @param options - `rotate`: their rotation in degrees clockwise, 0 when left out.
   * @throws {@link LaminaPdfError} `unknown-page` for an anchor that isn't a page of the
   *   document; as {@link Document.apply}.
   *
   * @since 0.3.0
   */
  insertBlankPages(at: PagePosition, count: number, size: PageSize, options?: InsertBlankPagesOptions): Edited {
    return this.apply([insertBlankPagesOp(at, count, size, options)]);
  }

  /**
   * Deletes `pages`, by ID, in one transaction (`deletePages`). The outline items, links, named
   * destinations and open action that pointed at a deleted page point at the nearest page left
   * (the next one, else the one before), or are removed with `references: "remove"`; the
   * result's `references` lists each one. The deleted pages stay in the file's earlier revisions
   * until a full rewrite (`save({ mode: "fullRewrite" })`).
   *
   * @param pages - the pages' IDs, each once.
   * @param options - `references`: `"retarget"` (the default) or `"remove"`.
   * @throws {@link LaminaPdfError} `no-pages-left` when `pages` is every page of the document;
   *   `unknown-page` for an ID that isn't a page of it; as {@link Document.apply}.
   *
   * @since 0.3.0
   */
  deletePages(pages: readonly string[], options?: DeletePagesOptions): Edited {
    return this.apply([deletePagesOp(pages, options)]);
  }

  /**
   * Moves `pages`, by ID, to `to` in one transaction (`movePages`). They take the order given
   * and keep their IDs; an anchor that is itself moved stands for the nearest page that stays.
   *
   * @param pages - the pages' IDs, each once, in the order they take.
   * @param to - `"start"`, `"end"`, or `{ before: id }` / `{ after: id }` of a page.
   * @throws {@link LaminaPdfError} `unknown-page` for an ID that isn't a page of the document; as
   *   {@link Document.apply}.
   *
   * @since 0.3.0
   */
  movePages(pages: readonly string[], to: PagePosition): Edited {
    return this.apply([movePagesOp(pages, to)]);
  }

  /**
   * Rotates `pages`, by ID, in one transaction (`rotatePages`): each shows at `angle`, or with
   * `mode: "turn"` turns by `angle` from the rotation it has.
   *
   * @param angle - degrees clockwise: 0, 90, 180 or 270.
   * @param options - `mode`: `"set"` (the default) or `"turn"`.
   * @throws {@link LaminaPdfError} `unknown-page` for an ID that isn't a page of the document; as
   *   {@link Document.apply}.
   *
   * @since 0.3.0
   */
  rotatePages(pages: readonly string[], angle: Rotation, options?: RotatePagesOptions): Edited {
    return this.apply([rotatePagesOp(pages, angle, options)]);
  }

  /**
   * Reverses the order of `pages`, by ID, among the places they hold, in one transaction
   * (`reversePages`): the first of them takes the last one's place, and so on, and the other
   * pages stay where they are. Pass every page's ID to reverse the whole document.
   *
   * @throws {@link LaminaPdfError} `unknown-page` for an ID that isn't a page of the document; as
   *   {@link Document.apply}.
   *
   * @since 0.3.0
   */
  reversePages(pages: readonly string[]): Edited {
    return this.apply([reversePagesOp(pages)]);
  }

  /**
   * Sets or removes boxes of `pages`, by ID, in one transaction (`setPageBoxes`). Each box is in
   * the page's own user space and must lie inside its media box (the new one, when `boxes` sets
   * it). A smaller crop box only hides content: the result's `croppedContentRemains` lists the
   * pages whose content is now partly hidden but still in the file, where text extraction finds
   * it. To remove it, redact it.
   *
   * @throws {@link LaminaPdfError} `invalid-op` for a box without an area, outside the media box
   *   or with a value that isn't finite; `unknown-page` for an ID that isn't a page of the
   *   document; as {@link Document.apply}.
   *
   * @since 0.4.0
   */
  setPageBoxes(pages: readonly string[], boxes: PageBoxes): Edited {
    return this.apply([setPageBoxesOp(pages, boxes)]);
  }

  /**
   * Crops `pages`, by ID, by `margins` of each page as it shows, in one transaction
   * (`cropPages`): rotation and user unit are taken into account, so one set of margins
   * crops pages of mixed sizes and rotations by the same visible amount. The result's
   * `croppedContentRemains` lists the pages whose cropped-away content is still in the file.
   *
   * @throws {@link LaminaPdfError} `invalid-op` for a negative margin or margins that leave no
   *   page; `unknown-page` for an ID that isn't a page of the document; as {@link Document.apply}.
   *
   * @since 0.4.0
   */
  cropPages(pages: readonly string[], margins: CropMargins): Edited {
    return this.apply([cropPagesOp(pages, margins)]);
  }

  /**
   * Gives `pages`, by ID, new paper of `size` in one transaction (`resizePages`). `size` is the
   * paper before `/Rotate`, as for `insertBlankPages`, so a page turned on its side stays turned.
   * By default the page as shown is scaled to fit and centred; `{ mode: "extend", anchor }`
   * keeps the content's size and places it at `anchor`. The links, notes, form fields, bookmarks,
   * named destinations and opening view that point into the page move with its content.
   *
   * @param options - `mode`: `"scale"` (the default) or `"extend"`; `anchor` for `"extend"`.
   * @throws {@link LaminaPdfError} `invalid-op` for a side not above 0 and at most 14,400 points;
   *   `unsupported-filter` for a page whose content uses a filter Lamina PDF can't decode;
   *   `unknown-page` for an ID that isn't a page of the document; as {@link Document.apply}.
   *
   * @since 0.4.0
   */
  resizePages(pages: readonly string[], size: PageSize, options?: ResizePagesOptions): Edited {
    return this.apply([resizePagesOp(pages, size, options)]);
  }

  /**
   * Shows `pages`, by ID, in `orientation` in one transaction (`setOrientation`): each page shown
   * the other way turns a quarter clockwise, and the rest, square ones included, stay as they
   * are. `"rotate"` (the default) turns it with `/Rotate`; `"swapBox"` swaps the paper's sides
   * and turns the content, annotations and destinations into it, for printers and tools that
   * ignore `/Rotate`.
   *
   * @throws {@link LaminaPdfError} as {@link Document.resizePages}.
   *
   * @since 0.4.0
   */
  setOrientation(pages: readonly string[], orientation: PageOrientation, method?: OrientationMethod): Edited {
    return this.apply([setOrientationOp(pages, orientation, method)]);
  }

  /**
   * Copies `pages`, by ID and in the order given, to `at` (`"start"`, `"end"`,
   * `{ before: id }` or `{ after: id }`), in one transaction (`duplicatePages`). A copy shares
   * its page's content and gets new IDs for itself and its annotations, listed in the result's
   * `pageOrder`. A form field's widget becomes a new field named `<name>#2` (or the next free
   * number) with its own value, and a signature's widget is not copied; the result's `fields`
   * lists both. In a tagged document the copy gets its own tags, except for content of
   * elements that run on to other pages, which stays untagged: the result's `tagsIncomplete`
   * lists those copies.
   *
   * @throws {@link LaminaPdfError} `unknown-page` for an ID that isn't a page of the document; as
   *   {@link Document.apply}.
   *
   * @since 0.3.0
   */
  duplicatePages(pages: readonly string[], at: PagePosition): Edited {
    return this.apply([duplicatePagesOp(pages, at)]);
  }

  /**
   * Adds another PDF as a source of pages for {@link Document.insertPagesFrom} and
   * {@link Document.replacePages}: its ID (the SHA-256 of its bytes, so the same file gets the
   * same ID everywhere and is added once) and its page IDs in order, which those ops name its
   * pages by. An encrypted file opens with `options.password`, which no op ever holds. Adding a
   * source changes nothing to save or undo. Copying from a source whose open password forbids
   * copying fails with `owner-password-required`; adding the same bytes again with the
   * permissions password lifts that (any other password changes nothing). The ID also names
   * the bytes as a blob: a page placed with `content.add` as `{ form: { blob: id, page } }` is
   * read from this source, with its password.
   *
   * @throws {@link LaminaPdfError} `wrong-password`, `password-required`, and the errors of a file
   *   that doesn't open.
   *
   * @since 0.3.0
   */
  addSource(bytes: Uint8Array | ArrayBuffer, options?: { readonly password?: string }): AddedSource {
    const data = bytesOf(bytes);
    return this.call(() => this.#doc.addSource(data, options?.password));
  }

  /**
   * Keeps `bytes` for the session (an attached file, a replacement image's JPEG or PNG) and
   * returns their ID, 64 hex digits (the SHA-256 of the bytes), which the `attachFile` op and a
   * `replaceImage` content edit name them by. The same bytes get the same ID everywhere and are
   * kept once. Adding bytes changes nothing to save or undo. Works in every module.
   *
   * @since 0.5.0
   */
  addBlob(bytes: Uint8Array | ArrayBuffer): string {
    const data = bytesOf(bytes);
    return this.call(() => this.#doc.addBlob(data));
  }

  /**
   * Copies `pages` of the source document `source` (IDs from {@link Document.addSource}), each
   * once and in the order given, to `at`, in one transaction (`insertPagesFrom`). The copies are
   * new pages with new IDs, listed in the result's `pageOrder`. Their annotations come along
   * unless `carry.annotations` is `false`; a link to a page left behind is removed (the result's
   * `linksRemoved`), and the named destinations the other links use come along. A form field
   * keeps its name, or takes the next free `<name>#<n>` when the name is taken (`carry.fields`
   * `"link"` shares the value instead, where it can); a signature's widget is left off. The
   * result's `fields` lists each. In a tagged document the copies keep their tags, with any
   * role, class or element ID already used another way renamed (`structureRenamed`); in an
   * untagged one they come without them (`tagsDropped`).
   *
   * @throws {@link LaminaPdfError} `unknown-source`; then `owner-password-required`, before the
   *   pages are looked at, when the source is encrypted, was added with a password that
   *   restricts what it allows, and doesn't allow copying (decided by the owner, #900; add its
   *   bytes again with the permissions password to lift that); `unknown-page`; as
   *   {@link Document.apply}.
   *
   * @since 0.3.0
   */
  insertPagesFrom(source: string, pages: readonly string[], at: PagePosition, carry?: Carry): Edited {
    return this.apply([insertPagesFromOp(source, pages, at, carry)]);
  }

  /**
   * Replaces `targets` with `pages` of the source document `source`, pair by pair, in one
   * transaction (`replacePages`): bookmarks, links and named destinations that pointed at a
   * replaced page point at the page that takes its place. Targets left over are deleted, and
   * pages left over follow the last copy. The copies come in as with
   * {@link Document.insertPagesFrom}.
   *
   * @throws {@link LaminaPdfError} `unknown-source`, then `owner-password-required`, as
   *   {@link Document.insertPagesFrom}; `unknown-page`, `no-pages-left`; as
   *   {@link Document.apply}.
   *
   * @since 0.3.0
   */
  replacePages(targets: readonly string[], source: string, pages: readonly string[], carry?: Carry): Edited {
    return this.apply([replacePagesOp(targets, source, pages, carry)]);
  }

  /**
   * Brings in every page of each of `sources` (IDs from {@link Document.addSource}, or a
   * `{ source, pages, title }` to choose pages or name the document) at `at`, one source after
   * another, in one transaction (`mergeDocuments`). Pages come in as with
   * {@link Document.insertPagesFrom}, and so do the documents' bookmarks (as `options.outline`
   * says), named destinations (renamed `<name>#<n>` when taken: the result's
   * `renamedDestinations`), layers and page labels. Bookmarks to pages left behind are dropped
   * (`bookmarksDropped`).
   *
   * @throws {@link LaminaPdfError} `unknown-source`, then `owner-password-required`, as
   *   {@link Document.insertPagesFrom}, for each source in turn; `unknown-page`; as
   *   {@link Document.apply}.
   *
   * @since 0.3.0
   */
  mergeDocuments(sources: readonly (string | MergeSource)[], at: PagePosition, options?: MergeOptions): Edited {
    const list = sources.map((s) => (typeof s === "string" ? { source: s } : s));
    return this.apply([mergeDocumentsOp(list, at, options)]);
  }

  /**
   * A new document of `pages` of this one, each once and in the order given, as this document
   * stands now: the pages with their annotations, the links between them, their form fields
   * (signature fields unsigned), their page labels, and their tags when this document is
   * tagged. Links to pages left behind are removed. Saving it writes a whole file holding only
   * what its pages use, with no password.
   *
   * @throws {@link LaminaPdfError} `unknown-page`; `no-pages-left` for no pages;
   *   `owner-password-required` when this document is encrypted, was opened with a password that
   *   restricts what it allows, and doesn't allow copying (decided by the owner, #900): give the
   *   permissions password with {@link Document.authenticateOwner} first.
   *
   * @since 0.3.0
   */
  extractPages(pages: readonly string[]): Document {
    const raw = this.call(() => this.#doc.extractPages([...pages]));
    return new Document(raw, this.instance);
  }

  /**
   * One new document per range of `ranges` (each a list of page IDs, as
   * {@link Document.extractPages} takes), in order.
   *
   * @throws {@link LaminaPdfError} as {@link Document.extractPages}.
   *
   * @since 0.3.0
   */
  exportRanges(ranges: readonly (readonly string[])[]): Document[] {
    const parts: Document[] = [];
    try {
      for (const pages of ranges) parts.push(this.extractPages(pages));
    } catch (e) {
      // The documents made before the failure have no other owner: free them now.
      for (const part of parts) part.free();
      throw e;
    }
    return parts;
  }

  /**
   * This document cut into new documents: `{ count }` pages each (the last holds what is left),
   * one per list of page IDs in `{ ranges }`, or one from each bookmark at depth
   * `{ bookmarks }` (1: the top level) to the next, the pages before the first making a part of
   * their own. Each part is made as {@link Document.extractPages} makes one, with the bookmarks
   * that go to its pages.
   *
   * @throws {@link LaminaPdfError} as {@link Document.extractPages}.
   *
   * @since 0.3.0
   */
  split(by: SplitBy): Document[] {
    const raws = this.call(() => this.#doc.split(by));
    return raws.map((raw) => new Document(raw, this.instance));
  }

  /**
   * How a save with `options` would go, without saving: the save strip's constraint, the
   * signatures and the edits they forbid, the mode or the refusal code, and the
   * conformance warnings. A save that would be refused is a plan with a `refusal`, not an error.
   *
   * @throws {@link LaminaPdfError} `unknown-option` / `invalid-argument` for bad options; reading errors.
   *
   * @since 0.2.0
   */
  plan(options?: SaveOptions): PlannedSave {
    return this.call(() => this.#doc.plan(options));
  }

  /**
   * The signature restrictions `op` would break if it were applied and saved: for warning
   * before an edit (a metadata change on a certified file, for example).
   *
   * @throws {@link LaminaPdfError} `invalid-argument` for a value that isn't an op; reading errors.
   *
   * @since 0.2.0
   */
  wouldViolate(op: Op): Violation[] {
    return this.call(() => this.#doc.wouldViolate(op as BaseOp));
  }

  /**
   * Undoes the newest transaction.
   *
   * @returns how it went (`outcome`) and the pages it touched (`touchedPages`, to draw again), or
   *   `undefined` when there is nothing to undo.
   * @throws {@link LaminaPdfError} `saved-not-rebased`; reading errors.
   *
   * @since 0.2.0
   */
  undo(): Reverted | undefined {
    this.#notInTransaction("undo");
    return this.call(() => this.#doc.undo());
  }

  /**
   * Redoes the newest undone transaction.
   *
   * @returns how it went (`outcome`) and the pages it touched (`touchedPages`), or `undefined`
   *   when there is nothing to redo.
   * @throws {@link LaminaPdfError} as {@link Document.undo}.
   *
   * @since 0.2.0
   */
  redo(): Reverted | undefined {
    this.#notInTransaction("redo");
    return this.call(() => this.#doc.redo());
  }

  /**
   * Saves and rebases onto the output (later edits and saves build on it).
   *
   * @param options - `mode` (`auto`, `incremental`, `fullRewrite`), overrides, output form.
   * @returns the file's bytes.
   * @throws {@link LaminaPdfError} `would-invalidate-signatures`, `requires-rewrite`,
   *   `owner-password-required` (a removal or new protection without the permissions password),
   *   `encryption-no-entropy`, …
   *
   * @since 0.2.0
   */
  save(options?: SaveOptions): Uint8Array<ArrayBuffer> {
    return this.saveWithReport(options).bytes;
  }

  /**
   * As {@link Document.save}, with the save's report (mode used, bytes written, renumbering, …).
   *
   * @throws {@link LaminaPdfError} as {@link Document.save}.
   *
   * @since 0.2.0
   */
  saveWithReport(options?: SaveOptions): { readonly bytes: Uint8Array<ArrayBuffer>; readonly report: SaveReport } {
    this.#notInTransaction("save");
    return this.call(() => this.#doc.save(withEntropy(options)));
  }

  /**
   * Writes what {@link Document.save} would, and leaves the document as it was: not rebased, its
   * changes still unsaved ({@link Document.hasUnsavedChanges}), the save-time stamp in the copy
   * only. For Save a copy, and for a copy to draw the pages from while edits stay unsaved.
   *
   * @throws {@link LaminaPdfError} as {@link Document.save}; the document is unchanged either way.
   *
   * @since 0.2.0
   */
  saveCopy(options?: SaveOptions): { readonly bytes: Uint8Array<ArrayBuffer>; readonly report: SaveReport } {
    this.#notInTransaction("saveCopy");
    return this.call(() => this.#doc.saveCopy(withEntropy(options)));
  }

  /**
   * A copy only for drawing the pages as they are now, for an edit session's redraws:
   * {@link Document.saveCopy} with signatures overridden, less what only a saved file needs (the
   * signature scan and removal, the conformance warnings, the save-time stamp). Never keep it as
   * the file.
   *
   * @throws {@link LaminaPdfError} as {@link Document.saveCopy}, less its signature refusals; the
   * document is unchanged either way.
   *
   * @since 0.10.0
   */
  drawCopy(options?: SaveOptions): { readonly bytes: Uint8Array<ArrayBuffer>; readonly report: SaveReport } {
    this.#notInTransaction("drawCopy");
    return this.call(() => this.#doc.drawCopy(withEntropy(options)));
  }

  /**
   * Makes `bytes`, the whole output of {@link Document.saveCopy}, the document's saved file (it
   * rebases onto them), once they are written where the document lives, so a failed write leaves
   * the document unsaved. `historyCleared` is the copy's report's. Nothing may change the document
   * in between.
   *
   * @throws {@link LaminaPdfError} `saved-not-rebased`; `not-rebased` when `bytes` can't be read.
   *
   * @since 0.2.0
   */
  adoptCopy(bytes: Uint8Array, historyCleared: boolean): void {
    this.#notInTransaction("adoptCopy");
    this.call(() => this.#doc.adoptCopy(bytes, historyCleared));
  }

  /**
   * A save as a job stepped by the caller (to keep a UI responsive).
   *
   * @throws {@link LaminaPdfError} `unknown-option` / `invalid-argument` for bad options.
   *
   * @since 0.2.0
   */
  saveJob(options?: SaveOptions): SaveJob {
    this.#notInTransaction("saveJob");
    return new SaveJob(
      this.call(() => this.#doc.saveJob(withEntropy(options))),
      this,
      this.instance,
    );
  }

  /**
   * Rebases onto `bytes`, the output of a save whose rebase failed (`not-rebased`).
   *
   * @throws {@link LaminaPdfError} `no-pending-save`; reading errors in `bytes`.
   *
   * @since 0.2.0
   */
  rebase(bytes: Uint8Array): void {
    this.#notInTransaction("rebase");
    this.call(() => this.#doc.rebase(bytes));
  }

  protected release(): void {
    this.#prepared?.free();
    this.#doc.free();
    // A range document's fetched bytes live in its sparse source.
    this.#range?.sparse.free();
  }
}
