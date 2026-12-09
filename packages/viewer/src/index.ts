// `@laminapdf/viewer` (ADR 0009): the web reader's viewer core: the document worker and its typed
// RPC (ViewerClient), and the viewer over them (createViewer). The parts inside (the layout, the
// canvas pool, the bitmap cache, the tile and zoom maths) are not exported: the README describes
// them, and their unit tests import them by path within the package.

export type { CanvasPoolOptions } from "./canvas/pool.js";
export type {
  PageReadOptions,
  RestartReason,
  ViewerCallOptions,
  ViewerEngine,
  ViewerEvent,
  ViewerEvents,
  ViewerOptions,
} from "./client.js";
export { ViewerClient } from "./client.js";
export {
  CLOSED_SESSION,
  type EditBlock,
  type EditFailure,
  type EditSession,
  type EditSessionState,
  type FailureListener,
  type RevertListener,
} from "./edit/session.js";
export { closeSource, mergeFiles, previewSource, renderSource, writeParts } from "./files.js";
export type { FindController, FindResult, FindState } from "./find/controller.js";
export type { FindOptions } from "./find/fold.js";
export type { FindSnippet } from "./find/page.js";
export { glyphMatches, type ReplaceHost, type ReplaceReport, replaceAll, replacementsFor } from "./find/replace.js";
export type {
  HistoryEntry,
  HistoryPlace,
  HistorySnapshot,
  HistoryState,
  NavigationHistory,
  NavigationHistoryOptions,
  ViewPosition,
} from "./history/history.js";
export type { Box, Move, PageFrame, PreviewShape } from "./layers/annotation-geometry.js";
export { annotationPreview, pageToUser } from "./layers/annotation-geometry.js";
export { AnnotationGesture, type GestureHost, type GestureState } from "./layers/annotation-gesture.js";
export {
  type AnnotationEngine,
  AnnotationLayer,
  type AnnotationLayerOptions,
  type AnnotationResize,
  type AnnotationViewer,
  type AnnotationWords,
} from "./layers/annotation-layer.js";
export { placeBox } from "./layers/box.js";
export type { CopyMode } from "./layers/copy.js";
export { type DesignRect, insidePage } from "./layers/form-design-geometry.js";
export {
  type DesignBadge,
  type DesignChange,
  type DesignDraw,
  type DesignItem,
  type DesignViewer,
  type DesignWords,
  FormDesignLayer,
  type FormDesignOptions,
  type SuggestionMark,
} from "./layers/form-design-layer.js";
export {
  type EntryVerdict,
  type FieldAccess,
  FormLayer,
  type FormLayerOptions,
  type FormLayerWords,
  type FormRules,
  type FormViewer,
} from "./layers/form-layer.js";
export {
  acceptsTyping,
  CALC_FUNCTIONS,
  type Helper,
  helperOf,
  inputModeOf,
  SEPARATORS,
  type ShownText,
  SPECIAL_KINDS,
} from "./layers/form-rules.js";
export type { LinkLayerOptions, LinkPreviewPointer, LinkPreviewRequest, LinkWords } from "./layers/link-layer.js";
export { type ExternalLink, externalLink, type OpenableLink } from "./layers/link-url.js";
export {
  SELECTION_PROPERTY,
  TEXT_CURSOR_PROPERTY,
  type TextLayerOptions,
  type TextSelection,
} from "./layers/text-layer.js";
export { isPageArrangement, type PageArrangement, type PageSize, type Rotation } from "./layout/page-layout.js";
export type { PageMoves } from "./layout/page-moves.js";
export { type NetworkSink, watchNetwork } from "./network/watch.js";
export type {
  AddedSource,
  BackendInit,
  BackendName,
  CommentSummaryRequest,
  ContentsPreview,
  DocumentSecurity,
  EditedCopy,
  EditHistory,
  EditResult,
  EditStep,
  ExportedPage,
  ExportedTiff,
  ExportPageOptions,
  ExportSummary,
  ExportTiffOptions,
  ExtractedPicture,
  ExtractedPictures,
  ExtractedText,
  ExtractPicturesOptions,
  ExtractTextOptions,
  FindPageResult,
  Forbidden,
  FormImportPlan,
  ImagesToPdfOptions,
  ImageToPdf,
  ImportedComments,
  ImportedFile,
  InspectionSummary,
  InspectionTab,
  InspectionTabData,
  LinksAndBookmarks,
  LoadProgress,
  MadeSummary,
  MergeFilesRequest,
  MethodName,
  Methods,
  NetworkRecord,
  NetworkSource,
  ObjectDetail,
  ObjectReferrers,
  OpenedDocument,
  PageTextData,
  Params,
  PartsOutput,
  PartsProgress,
  PolicyViolation,
  PrintedPage,
  PrintOptions,
  Priority,
  ReadingBlock,
  RemoteSource,
  RenderedBitmap,
  ReplayedStep,
  Result,
  RevertedStep,
  SavedCopy,
  SignatureName,
  SourceInit,
  SourcePreview,
  StreamRead,
  StructureData,
  TextRunData,
  ViewerOpenOptions,
  WorkerMemory,
  WorkerNetworkLog,
  WrittenParts,
} from "./protocol.js";
export { EMPTY_HISTORY, HISTORY_DEPTH } from "./protocol.js";
export { authenticateOwner, documentSecurity, signatureNames } from "./security.js";
export { CACHE_FOLDER } from "./source/opfs.js";
export { type ThumbnailSource, ThumbnailStrip, type ThumbnailStripOptions } from "./thumbnails/strip.js";
export type { LinkPreviewPicture } from "./view/previews.js";
export type {
  CreateViewerOptions,
  InvalidatedPage,
  PageLayer,
  PageRegionOptions,
  PageRenderState,
  RenderStats,
  RestoreOptions,
  ViewerEventMap,
  ViewState,
} from "./view/viewer.js";
export { createViewer, Viewer } from "./view/viewer.js";
export { ZipWriter } from "./zip/writer.js";
export type { DocumentPoint, Point, Zoom, ZoomMode } from "./zoom/zoom.js";
export { MAX_ZOOM, MIN_ZOOM } from "./zoom/zoom.js";
