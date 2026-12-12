// What an editor needs only once a document is open: the History tab, the edit commands and the
// interaction modes' registry. They are `@laminapdf/ui/editing`, an entry of their own, so an app
// can load them with import() when a document opens instead of at start (#380), as it does
// `./dialogs`. Their types, and the edit session's words the top bar shows, are in the root entry.

export { editCommands, registerEditCommands } from "./commands/edit-commands.js";
export type { AttachmentFieldsProps, SoundFieldsProps } from "./comment/attachment-inspector.js";
export {
  ATTACHMENT_ICONS,
  type AttachmentIconName,
  BORDER_STYLES,
  type BorderStyleName,
  COMMENT_TOOLS,
  type CommentColour,
  type CommentTool,
  DYNAMIC_STAMPS,
  type DynamicStampName,
  FILL_COLOURS,
  isMarkup,
  LINE_COLOURS,
  LINE_ENDINGS,
  type LineEndingName,
  MARKUP_KINDS,
  type MarkupKind,
  PICKER_STAMPS,
  type PickerStamp,
  registerCommentCommands,
  SHAPE_KINDS,
  type ShapeKind,
  TEXT_ALIGNMENTS,
  TEXT_FONTS,
  TEXT_KINDS,
  type TextAlignment,
  type TextKind,
  TOUCH_TOOLS,
  type TouchTool,
  textCommand,
  toolCommand,
} from "./comment/commands.js";
export {
  COMMENT_STATUSES,
  type CommentReplyItem,
  type CommentStatus,
  type CommentThreadActions,
  CommentThreadDetail,
  type CommentThreadItem,
  CommentThreadSummary,
  STATUS_ICON,
  type StatusChoice,
} from "./comment/comment-thread.js";
export {
  COMMENT_SORTS,
  type CommentFilterOption,
  type CommentFilterSection,
  type CommentPageGroup,
  type CommentSort,
  CommentsPanel,
  type CommentsPanelProps,
} from "./comment/comments-panel.js";
export {
  type CommentExportPreview,
  ExportCommentsDialog,
  type ExportCommentsDialogProps,
} from "./comment/export-dialog.js";
export { FlattenCommentsDialog, type FlattenCommentsDialogProps } from "./comment/flatten-dialog.js";
export { ImportCommentsDialog, type ImportCommentsDialogProps, type ImportFile } from "./comment/import-dialog.js";
export { AnnotationInspector, type AnnotationInspectorProps, type InspectorChoice } from "./comment/inspector.js";
export {
  type CommentExportChoice,
  type CommentExportFormat,
  type CommentExportScope,
  EXPORT_FORMATS,
  exportName,
  exportType,
  type FlattenAction,
  type FlattenAnswer,
  type FlattenChoice,
  type FlattenCounts,
  type FlattenSignatures,
  type ImportMode,
  type NotDrawn,
  notDrawn,
  paperSize,
  type ScopeCounts,
  type SummaryChoice,
  type SummaryComments,
  startChoice,
} from "./comment/interchange.js";
export { kindName as summaryKindName } from "./comment/kind-name.js";
export { type InterchangeMenu, useInterchangeMenu } from "./comment/panel-menu.js";
export type { CustomStampItem, StampChoice, StampPickerProps } from "./comment/stamp-picker.js";
export {
  CommentSummaryDialog,
  type CommentSummaryDialogProps,
  type SummaryCount,
  type SummaryOpened,
  type SummaryRun,
} from "./comment/summary-dialog.js";
export { summaryWords } from "./comment/summary-words.js";
export type { TextFieldsProps } from "./comment/text-inspector.js";
export { CommentToolbar, type CommentToolbarProps } from "./comment/toolbar.js";
export {
  AnnotateBar,
  type AnnotateBarProps,
  OptionsStrip,
  ToolShelf,
  type ToolShelfProps,
  type TouchOptions,
} from "./comment/touch-bars.js";
export type { StepperPlace } from "./components/stepper.js";
export {
  CONTENT_COLOURS,
  CONTENT_DASHES,
  CONTENT_SHAPE_ICONS,
  CONTENT_SHAPES,
  CONTENT_TEXT_SIZES,
  CONTENT_TOOLS,
  type ContentColour,
  type ContentPaint,
  type ContentShape,
  type ContentTool,
  type CustomColour,
  contentCommands,
  hexOfRgb,
  isCustomColour,
  registerContentCommands,
} from "./content/commands.js";
export {
  AltTextDialog,
  type AltTextDialogProps,
  type SymbolChoice,
  SymbolPicker,
  type SymbolPickerProps,
  type SymbolSection,
  UnsupportedImageDialog,
  type UnsupportedImageDialogProps,
} from "./content/dialogs.js";
export { type EditsSummary, editsSummary } from "./content/edits-summary.js";
export {
  type ContentChoice,
  type ContentFontOption,
  type ContentGeometry,
  type ContentImageFields,
  ContentInspector,
  type ContentInspectorProps,
  type ContentPointFields,
  type ContentShapeFields,
  type ContentTextFields,
  type ContentVectorFields,
} from "./content/inspector.js";
export type { OpenFontOffer } from "./content/open-font-offer.js";
export {
  ParagraphInspector,
  type ParagraphInspectorProps,
  type ParagraphNotice,
} from "./content/paragraph-inspector.js";
export { ContentToolbar, type ContentToolbarProps } from "./content/toolbar.js";
export { type BookmarkMove, dropMove, keyMove, placeOf, type SiblingAt } from "./edit/bookmark-moves.js";
export {
  BookmarkEditor,
  type BookmarkEditorProps,
  type BookmarkItem,
  type BookmarkStep,
  type BookmarkStyle,
  bookmarkWords,
} from "./edit/bookmarks.js";
export {
  ClaimBadges,
  type ClaimId,
  type ClaimIssue,
  type ClaimsAnswer,
  ClaimsCheckDialog,
  ClaimsStrip,
  type ClaimsView,
} from "./edit/claims-ui.js";
export {
  type ContentsChoice,
  type ContentsInsert,
  ContentsPageDialog,
  type ContentsPageDialogProps,
  type ContentsPreviewEntry,
} from "./edit/contents-page.js";
export { EditArea } from "./edit/edit-area.js";
export { HistoryPanel, type HistoryPanelProps } from "./edit/history-panel.js";
export {
  type AddressCheck,
  LinkEditor,
  type LinkEditorProps,
  type LinkGoal,
  LinkPanel,
  type LinkPanelProps,
  type LinkWord,
  linkWords,
  mailParts,
  mailUri,
} from "./edit/link-editor.js";
export {
  type NamedDestinationRow,
  NamedDestinationsDialog,
  type NamedDestinationsDialogProps,
} from "./edit/named-destinations.js";
export { blockedReason, forbiddenReason, revertedText } from "./edit/outcome.js";
export {
  ConformanceDialog,
  type CopyKind,
  conflictLine,
  RemoveSignaturesDialog,
  type RestrictionKind,
  SaveButton,
  type SavePlanSlice,
  type SaveSignature,
  SaveStrip,
  SignatureDetails,
  type SignatureRestriction,
  signatureKind,
} from "./edit/save-ui.js";
export {
  type CalculatedField,
  CalculationOrderDialog,
  type CalculationOrderDialogProps,
} from "./forms/calculation-order-dialog.js";
export { formCommands, registerFormCommands } from "./forms/commands.js";
export { FieldConflictDialog, type FieldConflictDialogProps } from "./forms/conflict-dialog.js";
export {
  type ExportChoice,
  ExportFormDataDialog,
  type ExportFormDataDialogProps,
  FlattenFormDialog,
  type FlattenFormDialogProps,
  type FormDataFileFormat,
  ImportErrorDialog,
  type ImportErrorDialogProps,
  nameFor,
  ResetFormDialog,
  type ResetFormDialogProps,
} from "./forms/data-dialogs.js";
export {
  DATE_PATTERNS,
  DesignBehaviour,
  type DesignBehaviourProps,
  type DesignBehaviourView,
  type DesignCalculation,
  type DesignFormat,
  type DesignFunction,
  type DesignNegative,
  type DesignRange,
  type DesignSeparator,
  type DesignSpecial,
} from "./forms/design-behaviour.js";
export {
  DESIGN_TOOL_ITEMS,
  DESIGN_TOOLS,
  type DesignTool,
  designCommands,
  registerDesignCommands,
} from "./forms/design-commands.js";
export { DesignFieldsPanel, type DesignFieldsPanelProps, type DesignRow } from "./forms/design-fields-panel.js";
export {
  type DesignFieldView,
  type DesignGeometry,
  DesignInspector,
  type DesignInspectorProps,
  type DesignKind,
  type DesignLock,
  type DesignOption,
  type DesignSeed,
} from "./forms/design-inspector.js";
export {
  SuggestionInspector,
  type SuggestionInspectorProps,
  type SuggestionKind,
  type SuggestionRow,
  SuggestionsLeaveDialog,
  type SuggestionsLeaveDialogProps,
  SuggestionsPanel,
  type SuggestionsPanelProps,
  type SuggestionView,
  suggestionTag,
} from "./forms/design-suggestions.js";
export {
  DesignLabelTools,
  type DesignLabelToolsProps,
  type DesignTabOrder,
  DesignTabOrderPanel,
  type DesignTabOrderPanelProps,
  type DesignTabStop,
  stopName,
} from "./forms/design-tab-order.js";
export { FormDesignToolbar, type FormDesignToolbarProps } from "./forms/design-toolbar.js";
export { type FieldRow, type FieldsNote, FieldsPanel, type FieldsPanelProps } from "./forms/fields-panel.js";
export { InvalidEntriesDialog, type InvalidEntriesDialogProps } from "./forms/invalid-dialog.js";
export {
  ScriptDetails,
  type ScriptDetailsProps,
  ScriptNotice,
  type ScriptNoticeProps,
  type ScriptReport,
  type ScriptRow,
} from "./forms/script-notice.js";
export {
  mayHaveSent,
  type SubmitField,
  SubmitFormDialog,
  type SubmitFormDialogProps,
  type SubmitPlan,
  type SubmitProblem,
} from "./forms/submit-dialog.js";
export { type FlatFormTool, FormToolbar, type FormToolbarProps } from "./forms/toolbar.js";
export { XfaNotice, type XfaNoticeKind, type XfaNoticeProps } from "./forms/xfa-notice.js";
// The words of the parts that load after startup, which only lazily loaded code (this entry's) reads.
export { type LaterMessageId, laterCountMessage, laterList, laterMessage } from "./later-messages.js";
export {
  ORGANISE_COMMANDS,
  type OrganiseCommand,
  PAGE_SETUP_COMMANDS,
  registerOrganiseCommands,
} from "./organise/commands.js";
export {
  BlankPagesDialog,
  type BlankSize,
  type BlankWhere,
  MoveToPageDialog,
  movedMessage,
  pageNamed,
  SignedPageDialog,
  selectionNote,
} from "./organise/dialogs.js";
export { ExistsDialog, type FilesExist } from "./organise/exists.js";
export {
  type FromFileChoice,
  type FromFileWhere,
  PagesFromFileDialog,
  type PagesFromFileDialogProps,
  type SourceFile,
} from "./organise/from-file.js";
export {
  type FromFileEdit,
  fromFileEdit,
  type MergeEdit,
  mergeEdit,
  sourceUnreadable,
} from "./organise/from-file-edit.js";
export {
  type LengthUnit,
  type Margins,
  type PageSize as SetupPageSize,
  unitFor,
} from "./organise/geometry.js";
export { type LabelRangeValue, pageLabels } from "./organise/labels.js";
export { PageLabelsDialog, type PageLabelsDialogProps } from "./organise/labels-dialog.js";
export {
  type MergeChoice,
  MergeDialog,
  type MergeDialogProps,
  type MergeFile,
  type MergeResult,
  unsharedClaims,
} from "./organise/merge.js";
export {
  ModeArea,
  OrganiseController,
  type OrganiseCopies,
  type OrganiseDialog,
  type OrganiseEditResult,
  type OrganiseEngine,
  OrganiseMode,
  type OrganiseModeCommand,
  type OrganiseModeProps,
  type OrganisePage,
  type OrganiseState,
  type OrganiseViewer,
  type OrganiseViolation,
  organiseActions,
  restrictionsOf,
} from "./organise/mode.js";
export { gapOf, type MoveTo, moveToGap, type PageMove, pageRanges, stepGap } from "./organise/moves.js";
export { type GridCommand, type GridPage, PageGrid } from "./organise/page-grid.js";
export {
  type ApplyTo,
  type Box,
  type BoxChanges,
  CropDialog,
  type CropDialogProps,
  PageBoxesDialog,
  type PageBoxesDialogProps,
  type PageBoxValues,
  type ResizeAnchor,
  type ResizeContent,
  ResizeDialog,
  type ResizeDialogProps,
} from "./organise/page-setup.js";
export {
  type Chapter,
  MAX_PARTS,
  type Part,
  type PartNaming,
  type PartsResult,
  partNames,
  partsAtBookmarks,
  partsEvery,
  partsOfRanges,
} from "./organise/parts.js";
export {
  deletedMessage,
  duplicatedMessage,
  insertedMessage,
  insertLabel,
  type OrganiseStep,
  stepLabel,
} from "./organise/report.js";
export type { PageSetupCommand } from "./organise/setup-actions.js";
export { type NamedPart, type SplitBy, SplitDialog, type SplitDialogProps } from "./organise/split.js";
export { OrganiseToolbar, THUMBNAIL_SCALES } from "./organise/toolbar.js";
export { type MarkChoice, PageMarksDialog, type PageMarksDialogProps } from "./pagemarks/dialog.js";
export type { MarkFont } from "./pagemarks/fields.js";
export type { MarkEdit, MarkStart } from "./pagemarks/form.js";
export {
  type ManagedKind,
  type ManagedMark,
  ManagePageMarksDialog,
  type ManagePageMarksDialogProps,
} from "./pagemarks/manage.js";
export {
  BATES_DEFAULT,
  type BatesValues,
  batesText,
  type DateFormat,
  HEADER_FOOTER_DEFAULT,
  type HeaderFooterValues,
  type MarkSlot,
  type MarkTab,
  type PageText,
  pagesText,
  SIDE_MARGIN,
  showTokens,
  textOfTab,
  WATERMARK_DEFAULT,
  type WatermarkValues,
  whereOf,
  writeTokens,
} from "./pagemarks/model.js";
export type { MarkImage } from "./pagemarks/preview-draw.js";
export { isoToPdfDate } from "./reader/properties-form.js";
export { REDACT_TOOLS, type RedactTool, redactCommands, registerRedactCommands } from "./redact/commands.js";
export { REDACT_FILLS, type RedactFill, RedactInspector, type RedactInspectorProps } from "./redact/inspector.js";
export {
  type RedactReview,
  RedactReviewPanel,
  type RedactReviewPanelProps,
  type RedactRow,
  rowName as redactRowName,
} from "./redact/review-panel.js";
export { RedactToolbar, type RedactToolbarProps } from "./redact/toolbar.js";
export { type CopyOutAsk, CopyOutDialog, type CopyOutDialogProps } from "./security/copy-out-dialog.js";
export { PasswordField, type PasswordFieldProps } from "./security/password-field.js";
export {
  choicesFrom as protectChoicesFrom,
  choicesOfPending,
  DEFAULT_CHOICES as DEFAULT_PROTECT_CHOICES,
  type ProtectChoices,
  type ProtectionInfo,
  type ProtectOptions,
  type ProtectPasswords,
  type ProtectSignature,
  setEncryptionOp,
} from "./security/protect.js";
export { ProtectDialog, type ProtectDialogProps } from "./security/protect-dialog.js";
export {
  errorCode,
  type ProtectDialogState,
  ProtectFlow,
  type ProtectHost,
  type ProtectionNow,
  type ProtectPhase,
  type ProtectState,
  type RemovePhase,
  type RemovePurpose,
} from "./security/protect-flow.js";
export {
  ProtectionPanel,
  type ProtectionPanelProps,
  ProtectionStatus,
  type ProtectionStatusProps,
} from "./security/protection-panel.js";
export { RemoveProtectionDialog, type RemoveProtectionDialogProps } from "./security/remove-dialog.js";
export {
  categoryName as sanitiseCategoryName,
  reportJson as sanitiseReportJson,
  type SanitiseCategoryName,
  type SanitiseReportData,
} from "./security/sanitise.js";
export { SanitiseDialog, type SanitiseDialogProps } from "./security/sanitise-dialog.js";
export {
  reportTime as sanitiseReportTime,
  type SanitiseDialogState,
  SanitiseFlow,
  type SanitiseHost,
  type SanitiseReportState,
  type SanitiseState,
  sanitiseReportText,
  saveSanitiseReport,
} from "./security/sanitise-flow.js";
export {
  type SanitiseExportFormat,
  SanitiseReportPanel,
  type SanitiseReportPanelProps,
} from "./security/sanitise-report.js";
export { type ToolViewer, toolsOf, useSessionTools } from "./tools/session-tools.js";
export { attachTools, handTool, SELECT_TOOL, TEXT_SELECT_TOOL, ToolRegistry } from "./tools/tools.js";
