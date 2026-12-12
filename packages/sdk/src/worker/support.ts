// Which members of the sync API the worker client serves, with their arity (0 for a
// getter): the client splits a call's arguments into the method's and the trailing
// `CallOptions`. Each map must name every member
// of its class except the excluded ones (`satisfies` makes a missing or extra name a `tsc`
// error), so adding a sync method forces a decision here: serve it, or exclude it with a reason.
import type { Document, PageRef } from "../document.js";

/**
 * Document members with no remote twin:
 * - `transact` takes a callback, which can't cross to a worker: use `apply` with ops;
 * - `saveJob` returns a job the caller steps: the remote `save`/`saveWithReport` are stepped
 *   jobs already, cancelled through `signal`;
 * - `extractJob` returns a job whose model results the caller provides between steps: run the
 *   model in the worker's own context, or extract on the main thread;
 * - `ensure` fetches a range document's bytes: the worker does that for every call;
 * - `content` is an object of methods: edit through `apply` with an `editContent`, `editText`,
 *   `setTextStyle`, `setAlt`, `addContentObject`, `updateContentObject` or `deleteContentObject`
 *   op, and read a page's objects, text runs and added objects on the main thread;
 * - `extractPages`, `exportRanges`, `split`, `signatureRevision` and `commentSummary` return new documents, which stay in
 *   the worker: save one on the main thread, or open the saved bytes with the client;
 * - `free` and `Symbol.dispose`: the remote handle's `close()` and `Symbol.asyncDispose`.
 *
 * @since 0.2.0
 */
export type ExcludedDocumentMembers =
  | "transact"
  | "saveJob"
  | "extractJob"
  | "extractPages"
  | "exportRanges"
  | "split"
  | "signatureRevision"
  | "commentSummary"
  | "ensure"
  | "content"
  | "free"
  | typeof Symbol.dispose;

/**
 * PageRef members with no remote twin: `free` and `Symbol.dispose`, since the worker frees a page
 * with its document.
 *
 * @since 0.2.0
 */
export type ExcludedPageMembers = "free" | typeof Symbol.dispose;

export type RemotableDocumentMember = Exclude<keyof Document, ExcludedDocumentMembers>;
export type RemotablePageMember = Exclude<keyof PageRef, ExcludedPageMembers>;

export const DOCUMENT_METHODS = {
  addBlob: 1,
  addSource: 2,
  adoptCopy: 2,
  apply: 1,
  applyLog: 1,
  attachFile: 4,
  attachFileAt: 5,
  attachFileOp: 4,
  attachmentBytes: 1,
  attachmentLimit: 0,
  attachments: 0,
  authenticateOwner: 1,
  canExtractText: 0,
  cancelRewrite: 0,
  cancelEncryption: 0,
  hasText: 0,
  collection: 0,
  colorProfiles: 0,
  commentThreads: 1,
  conformance: 0,
  contentsListing: 1,
  createContentsPage: 1,
  cropPages: 2,
  calloutAt: 4,
  caretAt: 2,
  deleteAnnotations: 1,
  deleteAttachment: 1,
  formFields: 0,
  formScripts: 0,
  encryptionInfo: 0,
  prepareSignature: 1,
  finishSignature: 1,
  fieldBehaviour: 1,
  formActions: 1,
  validateField: 2,
  fieldAccepts: 2,
  calculate: 0,
  calculationOrder: 0,
  fillForm: 2,
  importFormData: 2,
  exportFormData: 2,
  resetFields: 1,
  flattenForm: 2,
  flattenAnnotations: 2,
  exportAnnotations: 1,
  previewImport: 2,
  importAnnotations: 2,
  deletePages: 2,
  destinationAt: 2,
  duplicatePages: 2,
  extract: 1,
  extractImages: 1,
  fonts: 1,
  hasPendingEncryption: 0,
  hasUnsavedChanges: 0,
  inkAt: 3,
  info: 0,
  initialView: 0,
  insertBlankPages: 4,
  insertContentsPage: 2,
  insertPagesFrom: 4,
  isEncrypted: 0,
  isTagged: 0,
  labelRanges: 0,
  lineAt: 4,
  linkOnArea: 3,
  linkOnText: 3,
  linksCsv: 0,
  linksJson: 0,
  markRedaction: 2,
  markRedactionArea: 2,
  markText: 3,
  mergeDocuments: 3,
  metadata: 0,
  movePages: 2,
  namedDestination: 1,
  namedDestinations: 0,
  noteAt: 4,
  object: 1,
  objectCount: 0,
  objectEntry: 1,
  objectSyntax: 1,
  objects: 0,
  outline: 0,
  outlineCsv: 0,
  outlineJson: 0,
  page: 1,
  pageAnnotations: 1,
  pageBoxes: 1,
  pageById: 1,
  pageCount: 0,
  pageInfo: 1,
  pageLinks: 1,
  pages: 0,
  plan: 1,
  polyAt: 3,
  properties: 0,
  rebase: 1,
  redactionMarks: 0,
  redactionSelection: 2,
  referencesTo: 1,
  redo: 0,
  reflow: 0,
  removeConformanceClaims: 1,
  removeEncryption: 0,
  removeMetadata: 2,
  removeXmpProperty: 3,
  removesEncryption: 0,
  replacePages: 4,
  replaceText: 4,
  replaceXmpPacket: 1,
  resizePages: 3,
  reversePages: 1,
  revisionCount: 0,
  revisions: 0,
  rewriteRequested: 0,
  rotatePages: 3,
  sanitise: 1,
  previewSanitise: 1,
  save: 1,
  saveCopy: 1,
  saveWithReport: 1,
  setEncryption: 1,
  setInitialView: 1,
  setMetadata: 2,
  setOrientation: 3,
  setPageBoxes: 2,
  setPageLabels: 1,
  setXmpProperty: 5,
  diffRevisions: 1,
  drawCopy: 1,
  signatureChecks: 1,
  signatureSigner: 3,
  shapeAt: 3,
  soundAsWav: 1,
  stampAt: 3,
  streamBytes: 3,
  structureTree: 0,
  suggestFields: 1,
  textBox: 1,
  textBoxAt: 3,
  tabOrder: 1,
  threads: 0,
  trailer: 0,
  undo: 0,
  updateAttachment: 2,
  validateSignatures: 2,
  warnings: 0,
  wouldViolate: 1,
  submitRequest: 2,
  xfa: 0,
  xfaFacts: 0,
  xmpPacket: 0,
} as const satisfies Record<RemotableDocumentMember, number>;

export const PAGE_METHODS = {
  id: 0,
  index: 0,
  info: 0,
  text: 1,
} as const satisfies Record<RemotablePageMember, number>;
