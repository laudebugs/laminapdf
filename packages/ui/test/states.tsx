// Every component in each state it can be put in through props, for the axe and size tests here
// and for the gallery's screenshots later. Hover and pressed come from real pointer events in
// the tests that need them, not from props, so shipped code carries nothing for tests.

import type { ReactElement } from "react";
import { type AttachmentData, AttachmentsPanel, type AttachmentsPanelProps, ThreadsPanel } from "../src/dialogs.ts";
import {
  AltTextDialog,
  AnnotateBar,
  AnnotationInspector,
  type AnnotationInspectorProps,
  BookmarkEditor,
  type BookmarkItem,
  bookmarkWords,
  CalculationOrderDialog,
  ClaimBadges,
  ClaimsCheckDialog,
  ClaimsStrip,
  type ClaimsView,
  CommentsPanel,
  type CommentsPanelProps,
  CommentThreadDetail,
  type CommentThreadItem,
  CommentThreadSummary,
  CommentToolbar,
  ContentInspector,
  type ContentInspectorProps,
  ContentToolbar,
  DesignFieldsPanel,
  type DesignFieldView,
  DesignInspector,
  type DesignInspectorProps,
  DesignLabelTools,
  DesignTabOrderPanel,
  EditArea,
  ExportFormDataDialog,
  FILL_COLOURS,
  FieldConflictDialog,
  FieldsPanel,
  FlattenFormDialog,
  FormDesignToolbar,
  FormToolbar,
  forbiddenReason,
  HistoryPanel,
  ImportErrorDialog,
  InvalidEntriesDialog,
  LINE_COLOURS,
  LinkEditor,
  ManagePageMarksDialog,
  OptionsStrip,
  OrganiseToolbar,
  PageGrid,
  PageMarksDialog,
  type PageMarksDialogProps,
  ParagraphInspector,
  type ParagraphInspectorProps,
  ResetFormDialog,
  SaveButton,
  type SavePlanSlice,
  SaveStrip,
  ScriptDetails,
  ScriptNotice,
  SubmitFormDialog,
  type SubmitPlan,
  SuggestionInspector,
  type SuggestionRow,
  SuggestionsLeaveDialog,
  SuggestionsPanel,
  SymbolPicker,
  ToolShelf,
  UnsupportedImageDialog,
  XfaNotice,
} from "../src/editing.ts";
import {
  Badge,
  Button,
  Checkbox,
  CrashNotice,
  DEFAULT_READER_SETTINGS,
  DocumentTabs,
  EmptyState,
  FindBar,
  FindResults,
  IconButton,
  ModeSwitcher,
  NetworkActivityPanel,
  NetworkIndicator,
  Notice,
  OfflineNotice,
  OpenFailure,
  OutlineRow,
  OutlineTree,
  type OutlineTreeItem,
  PageAppearanceChips,
  PageAppearanceFields,
  PageInput,
  PageLabel,
  ProgressBar,
  Radio,
  RadioGroup,
  type ReaderState,
  ReaderTopBar,
  RecentList,
  RemoteFailure,
  RepairDetails,
  RepairedNotice,
  RestoreNotice,
  SegmentedTabs,
  Select,
  SessionNetworkPanel,
  ShortcutChip,
  Skeleton,
  Skeletons,
  StatusBarItem,
  SwatchGroup,
  Switch,
  TabPanel,
  TextArea,
  TextInput,
  Thumbnail,
  Toast,
  ToggleButton,
  ToolToggle,
  WholeFileDownload,
  ZoomControl,
} from "../src/index.ts";
import { stepThreadPart } from "../src/reader/threads.ts";
import { ReaderSettingsPanel, ReaderView } from "../src/reader-mode.ts";
import { WithCommands } from "./commands.tsx";
import { FakeEdits, FakeFind, FakeViewer, fakeFile } from "./fakes.ts";
import { inspectorExamples } from "./states-inspector.tsx";
import { protectExamples } from "./states-protect.tsx";
import { redactExamples } from "./states-redact.tsx";
import { sanitiseExamples } from "./states-sanitise.tsx";

/** One rendering of one component in one state. */
export interface Example {
  /** The exported component it shows. */
  component: string;
  /** The state, in words. */
  state: string;
  /** The element. */
  element: () => ReactElement;
}

const noop = () => {};
const MODES = [
  { id: "read", label: "Read", icon: "file" as const },
  { id: "comment", label: "Comment", icon: "file" as const },
  { id: "organise", label: "Organise", icon: "file" as const },
] as const;
const TABS = [
  { id: "pages", label: "Pages", icon: "file" as const },
  { id: "outline", label: "Outline", icon: "file" as const },
  { id: "attachments", label: "Attachments", icon: "file" as const },
] as const;
const SWATCHES = [
  { id: "yellow", label: "Yellow", icon: "file" as const, color: "annotation-yellow" },
  { id: "green", label: "Green", icon: "file" as const, color: "annotation-green" },
  { id: "blue", label: "Blue", icon: "file" as const, color: "annotation-blue" },
  { id: "pink", label: "Pink", icon: "file" as const, color: "annotation-pink" },
] as const;
const APPEARANCE_LABELS = { original: "Original", sepia: "Sepia", dark: "Dark", "high-contrast": "High contrast" };
const OPTIONS = [
  { value: "a4", label: "A4" },
  { value: "letter", label: "Letter" },
] as const;

const documentTabs: Example[] = [
  {
    component: "DocumentTabs",
    state: "three tabs, the second shown",
    element: () => (
      <DocumentTabs
        tabs={[
          { id: "1", title: "report.pdf" },
          { id: "2", title: "Board papers, November 2026, final.pdf" },
          { id: "3", title: "notes.pdf" },
        ]}
        active="2"
        onActivate={() => {}}
        onClose={() => {}}
        onReorder={() => {}}
        moves={[{ id: "new", label: "Move tab to new window", icon: "file" as const }]}
        onMove={() => {}}
        platform="mac"
      />
    ),
  },
  {
    component: "DocumentTabs",
    state: "restored, one file missing (S02-tab-missing)",
    element: () => (
      <DocumentTabs
        tabs={[
          { id: "1", title: "report.pdf", detail: "Page 12" },
          { id: "2", title: "Q2-board-report.pdf", missing: true },
          { id: "3", title: "notes.pdf", detail: "Page 3" },
        ]}
        active="2"
        onActivate={() => {}}
        onClose={() => {}}
        platform="mac"
      />
    ),
  },
  {
    component: "DocumentTabs",
    state: "no tab shown (an error in the window)",
    element: () => (
      <DocumentTabs
        tabs={[
          { id: "1", title: "report.pdf" },
          { id: "2", title: "notes.pdf" },
        ]}
        active={undefined}
        onActivate={() => {}}
        onClose={() => {}}
        platform="other"
      />
    ),
  },
];

const buttons: Example[] = [
  ...(["primary", "secondary", "outline", "ghost", "danger", "danger-filled"] as const).flatMap((variant) => [
    { component: "Button", state: variant, element: () => <Button variant={variant}>Save</Button> },
    {
      component: "Button",
      state: `${variant} disabled`,
      element: () => (
        <Button variant={variant} isDisabled>
          Save
        </Button>
      ),
    },
  ]),
  ...([30, 26] as const).map((size) => ({
    component: "Button",
    state: `size ${size}`,
    element: () => <Button size={size}>Open</Button>,
  })),
  { component: "Button", state: "icon and text", element: () => <Button icon="download">Download</Button> },
  ...(["secondary", "primary", "danger-filled"] as const).map((variant) => ({
    component: "Button",
    state: variant === "secondary" ? "pending" : `${variant} pending`,
    element: () => (
      <Button variant={variant} isPending>
        Saving
      </Button>
    ),
  })),
  ...([26, 28, 32] as const).map((size) => ({
    component: "IconButton",
    state: `size ${size}`,
    element: () => <IconButton label="Find in document" icon="find" size={size} />,
  })),
  { component: "IconButton", state: "disabled", element: () => <IconButton label="Undo" icon="undo" isDisabled /> },
  { component: "IconButton", state: "pending", element: () => <IconButton label="Save" icon="download" isPending /> },
];

const toggles: Example[] = [
  { component: "ToggleButton", state: "off", element: () => <ToggleButton icon="sidebar">Sidebar</ToggleButton> },
  {
    component: "ToggleButton",
    state: "on",
    element: () => (
      <ToggleButton icon="sidebar" defaultSelected>
        Sidebar
      </ToggleButton>
    ),
  },
  {
    component: "ToggleButton",
    state: "icon only",
    element: () => <ToggleButton icon="reader" aria-label="Reader" />,
  },
  { component: "ToolToggle", state: "off", element: () => <ToolToggle icon="highlight">Highlight</ToolToggle> },
  {
    component: "ToolToggle",
    state: "on",
    element: () => (
      <ToolToggle icon="highlight" defaultSelected>
        Highlight
      </ToolToggle>
    ),
  },
  {
    component: "ToolToggle",
    state: "disabled",
    element: () => (
      <ToolToggle icon="comment" isDisabled>
        Note
      </ToolToggle>
    ),
  },
  {
    component: "ToolToggle",
    state: "on, disabled",
    element: () => (
      <ToolToggle icon="highlight" defaultSelected isDisabled>
        Highlight
      </ToolToggle>
    ),
  },
  {
    component: "ToggleButton",
    state: "disabled",
    element: () => (
      <ToggleButton icon="sidebar" isDisabled>
        Sidebar
      </ToggleButton>
    ),
  },
  {
    component: "ModeSwitcher",
    state: "Read",
    element: () => <ModeSwitcher aria-label="Mode" modes={MODES} value="read" onChange={noop} />,
  },
  {
    component: "SegmentedTabs",
    state: "Pages",
    element: () => (
      <SegmentedTabs aria-label="Sidebar" tabs={TABS} selectedKey="pages" onSelectionChange={noop}>
        {TABS.map((tab) => (
          <TabPanel key={tab.id} id={tab.id}>
            {tab.label} panel
          </TabPanel>
        ))}
      </SegmentedTabs>
    ),
  },
];

const fields: Example[] = [
  { component: "TextInput", state: "empty", element: () => <TextInput label="Title" placeholder="Untitled" /> },
  {
    component: "TextInput",
    state: "with help",
    element: () => <TextInput label="Author" description="Shown in the document's properties" defaultValue="A. Lee" />,
  },
  {
    component: "TextInput",
    state: "invalid",
    element: () => <TextInput label="Page" defaultValue="40" errorMessage="Enter a page from 1 to 24" />,
  },
  {
    component: "TextInput",
    state: "disabled",
    element: () => <TextInput label="Producer" defaultValue="Lamina PDF" isDisabled />,
  },
  {
    component: "TextInput",
    state: "read-only",
    element: () => <TextInput label="Created" defaultValue="14 November 2026" isReadOnly />,
  },
  {
    component: "TextArea",
    state: "with text",
    element: () => <TextArea label="Note" defaultValue="Check the totals." />,
  },
  {
    component: "TextArea",
    state: "invalid",
    element: () => <TextArea label="Note" defaultValue="" errorMessage="Write a note to add it" />,
  },
  {
    component: "TextArea",
    state: "read-only",
    element: () => <TextArea label="Note" defaultValue="Checked by the auditor." isReadOnly />,
  },
  {
    component: "TextArea",
    state: "disabled",
    element: () => <TextArea label="Note" defaultValue="Check the totals." isDisabled />,
  },
  {
    component: "Select",
    state: "chosen",
    element: () => <Select label="Paper size" options={OPTIONS} value="a4" onChange={noop} />,
  },
  {
    component: "Select",
    state: "disabled",
    element: () => <Select label="Paper size" options={OPTIONS} value="a4" onChange={noop} isDisabled />,
  },
  {
    component: "Select",
    state: "invalid",
    element: () => (
      <Select
        label="Paper size"
        options={OPTIONS}
        value="a4"
        onChange={noop}
        errorMessage="Choose a size the printer supports"
      />
    ),
  },
];

const choices: Example[] = [
  { component: "Checkbox", state: "off", element: () => <Checkbox>Highlight fields</Checkbox> },
  { component: "Checkbox", state: "on", element: () => <Checkbox defaultSelected>Highlight fields</Checkbox> },
  { component: "Checkbox", state: "mixed", element: () => <Checkbox isIndeterminate>All pages</Checkbox> },
  { component: "Checkbox", state: "disabled", element: () => <Checkbox isDisabled>Locked</Checkbox> },
  {
    component: "Checkbox",
    state: "on, disabled",
    element: () => (
      <Checkbox defaultSelected isDisabled>
        Locked
      </Checkbox>
    ),
  },
  {
    component: "RadioGroup",
    state: "one chosen",
    element: () => (
      <RadioGroup label="Pages" defaultValue="all">
        <Radio value="all">All pages</Radio>
        <Radio value="current">Current page</Radio>
      </RadioGroup>
    ),
  },
  {
    component: "RadioGroup",
    state: "disabled",
    element: () => (
      <RadioGroup label="Pages" defaultValue="all" isDisabled>
        <Radio value="all">All pages</Radio>
        <Radio value="current">Current page</Radio>
      </RadioGroup>
    ),
  },
  {
    component: "RadioGroup",
    state: "invalid",
    element: () => (
      <RadioGroup label="Format" errorMessage="Choose a format">
        <Radio value="pdf">PDF</Radio>
        <Radio value="png">PNG</Radio>
      </RadioGroup>
    ),
  },
  { component: "Switch", state: "off", element: () => <Switch>Show thumbnails</Switch> },
  { component: "Switch", state: "on", element: () => <Switch defaultSelected>Show thumbnails</Switch> },
  { component: "Switch", state: "disabled", element: () => <Switch isDisabled>Show thumbnails</Switch> },
  {
    component: "Switch",
    state: "on, disabled",
    element: () => (
      <Switch defaultSelected isDisabled>
        Show thumbnails
      </Switch>
    ),
  },
];

const pickers: Example[] = [
  {
    component: "SwatchGroup",
    state: "24 px",
    element: () => <SwatchGroup label="Colour" swatches={SWATCHES} value="yellow" onChange={noop} />,
  },
  {
    component: "SwatchGroup",
    state: "28 px",
    element: () => <SwatchGroup label="Colour" swatches={SWATCHES} value="blue" onChange={noop} size={28} />,
  },
  {
    component: "PageAppearanceChips",
    state: "Sepia",
    element: () => (
      <PageAppearanceChips aria-label="Page appearance" labels={APPEARANCE_LABELS} value="sepia" onChange={noop} />
    ),
  },
  {
    component: "PageAppearanceFields",
    state: "Dark, this document",
    element: () => <PageAppearanceFields value="dark" onChange={noop} scope="document" onScopeChange={noop} />,
  },
  {
    component: "PageAppearanceFields",
    state: "No document open",
    element: () => <PageAppearanceFields value="original" onChange={noop} />,
  },
];

const page = () => <span style={{ display: "block", blockSize: "100%", background: "var(--paper-page-paper)" }} />;
const rail: Example[] = [
  {
    component: "Thumbnail",
    state: "current",
    element: () => (
      <Thumbnail label="Page 3, 3 of 24" number="3" isCurrent>
        {page()}
      </Thumbnail>
    ),
  },
  { component: "Thumbnail", state: "other page", element: () => <Thumbnail label="Page A-1, 22 of 24" number="A-1" /> },
  {
    component: "Thumbnail",
    state: "phone",
    element: () => <Thumbnail label="Page 4, 4 of 24" number="4" size="phone" />,
  },
  {
    component: "OutlineRow",
    state: "current, expanded",
    element: () => (
      <OutlineRow
        title="2. Repairs backlog"
        page="3"
        href="#repairs"
        isCurrent
        toggle={{ isExpanded: true, onExpandedChange: noop, label: "Sections in 2. Repairs backlog" }}
      />
    ),
  },
  {
    component: "OutlineRow",
    state: "level 2",
    element: () => <OutlineRow title="Open repairs by region" page="3" level={2} onPress={noop} toggle="space" />,
  },
  {
    component: "OutlineTree",
    state: "nested, current section open",
    element: () => <OutlineTree items={OUTLINE} current="1.1" onNavigate={noop} />,
  },
  {
    component: "OutlineTree",
    state: "closed",
    element: () => <OutlineTree items={OUTLINE.map((i) => ({ ...i, open: false }))} onNavigate={noop} />,
  },
  {
    component: "OutlineRow",
    state: "collapsed",
    element: () => (
      <OutlineRow
        title="3. Budget"
        page="7"
        href="#budget"
        toggle={{ isExpanded: false, onExpandedChange: noop, label: "Sections in 3. Budget" }}
      />
    ),
  },
];

const status: Example[] = [
  {
    component: "StatusBarItem",
    state: "with an icon",
    element: () => (
      <StatusBarItem icon="sync" onPress={noop}>
        Comments synced 10:32
      </StatusBarItem>
    ),
  },
  {
    component: "StatusBarItem",
    state: "disabled",
    element: () => (
      <StatusBarItem icon="sync" isDisabled>
        Comments synced 10:32
      </StatusBarItem>
    ),
  },
  {
    component: "NetworkIndicator",
    state: "nothing sent",
    element: () => (
      <NetworkIndicator
        count="0 network requests for this document"
        explanation="· Offline-safe: nothing uploaded"
        onPress={noop}
      />
    ),
  },
  {
    component: "NetworkIndicator",
    state: "warning",
    element: () => (
      <NetworkIndicator count="2 network requests" explanation="· to files.example.org" warning onPress={noop} />
    ),
  },
  {
    component: "RepairedNotice",
    state: "default",
    element: () => <RepairedNotice label="Repaired on open" details="Details" onPress={noop} />,
  },
  { component: "PageLabel", state: "default", element: () => <PageLabel>Page 3 · Repairs backlog</PageLabel> },
  {
    component: "ShortcutChip",
    state: "macOS",
    element: () => <ShortcutChip keys={{ mac: "Mod+Alt+E", other: "Mod+Shift+E" }} platform="mac" />,
  },
  {
    component: "ShortcutChip",
    state: "Windows and Linux",
    element: () => <ShortcutChip keys={{ mac: "Mod+Alt+E", other: "Mod+Shift+E" }} platform="other" />,
  },
];

const feedback: Example[] = [
  ...(["neutral", "positive", "warning", "danger"] as const).map((tone) => ({
    component: "Notice",
    state: tone,
    element: () => (
      <Notice tone={tone} title="Approximate layout.">
        This file has no tags, so the reading order is a guess.
      </Notice>
    ),
  })),
  { component: "Toast", state: "plain", element: () => <Toast>Copied</Toast> },
  {
    component: "Toast",
    state: "with an action",
    element: () => <Toast action={{ label: "Undo", onPress: noop }}>Highlight deleted</Toast>,
  },
  {
    component: "EmptyState",
    state: "with an action",
    element: () => (
      <EmptyState icon="list" title="This file has no outline" actions={<Button variant="ghost">Show pages</Button>}>
        Use Pages to move through it.
      </EmptyState>
    ),
  },
  { component: "EmptyState", state: "title only", element: () => <EmptyState title="No attachments" /> },
  { component: "ProgressBar", state: "62%", element: () => <ProgressBar label="Saving…" value={62} /> },
  { component: "ProgressBar", state: "indeterminate", element: () => <ProgressBar label="Opening…" /> },
  {
    component: "Skeletons",
    state: "a panel's rows while it reads",
    element: () => (
      <Skeletons>
        <Skeleton inlineSize="60%" />
        <Skeleton />
        <Skeleton inlineSize="80%" />
      </Skeletons>
    ),
  },
  ...(["neutral", "accent", "warning", "danger"] as const).map((tone) => ({
    component: "Badge",
    state: tone,
    element: () => <Badge tone={tone}>Approximate</Badge>,
  })),
  {
    component: "Badge",
    state: "positive with an icon",
    element: () => (
      <Badge tone="positive" icon="check">
        Signature valid
      </Badge>
    ),
  },
];

/** A store that always holds `state`. */
const holding = (state: ReaderState) => ({ getState: () => state, subscribe: () => () => undefined });
const file = fakeFile("Q3-board-report.pdf");
const LABELS = [...Array.from({ length: 21 }, (_, n) => String(n + 1)), "A-1", "A-2", "A-3"];
const MORE = { items: [{ id: "open", label: "Open another file…", icon: "file" as const }], onAction: noop };

/** The shell's handlers the top bar's toggle and Commands button run. */
const SHELL = { "view.toggle-sidebar": noop, "palette.open": noop };

const FIND_ACTIONS = {
  "find.next": noop,
  "find.previous": noop,
  "find.match-case": noop,
  "find.whole-words": noop,
  "find.close": noop,
};

const findBar: Example[] = [
  {
    component: "FindBar",
    state: "done: 3 of 9",
    element: () => {
      const reader = holding({ phase: "open", file, pageCount: 24, mode: "select" });
      const find = new FakeFind({
        query: "repairs",
        total: 9,
        current: 2,
        searched: 24,
        options: { wholeWords: true },
      });
      return (
        <WithCommands reader={reader} viewer={new FakeViewer()} actions={FIND_ACTIONS}>
          <FindBar find={find} onClose={noop} />
        </WithCommands>
      );
    },
  },
  {
    component: "FindBar",
    state: "counting, with pages without text",
    element: () => {
      const reader = holding({ phase: "open", file, pageCount: 24, mode: "select" });
      const find = new FakeFind({ query: "repairs", total: 40, searched: 14, done: false, pagesWithoutText: 4 });
      return (
        <WithCommands reader={reader} viewer={new FakeViewer()} actions={FIND_ACTIONS}>
          <FindBar find={find} onClose={noop} />
        </WithCommands>
      );
    },
  },
  {
    component: "FindBar",
    state: "no matches",
    element: () => {
      const reader = holding({ phase: "open", file, pageCount: 24, mode: "select" });
      const find = new FakeFind({ query: "backlogs", searched: 24 });
      return (
        <WithCommands reader={reader} viewer={new FakeViewer()} actions={FIND_ACTIONS}>
          <FindBar find={find} onClose={noop} />
        </WithCommands>
      );
    },
  },
];

/** A page's results heading, as the reader makes them. */
const resultHeading = (page: number) => (page === 2 ? "Page 3 · Repairs backlog" : `Page ${page + 1}`);
const RESULTS = [
  { ordinal: 0, page: 2, snippet: { before: "…the ", match: "repairs", after: " backlog for the third quarter…" } },
  { ordinal: 1, page: 2, snippet: { before: "Open ", match: "repairs", after: " are listed by site." } },
  { ordinal: 2, page: 6, snippet: { before: "…when ", match: "repairs", after: " ran over budget." } },
];

/** The History tab's steps, as O01 draws them. */
const STEPS = ["Rotate page 5", "Rotate page 2", "Rotate page 5", "Change the title"];
const AT = {
  formatTime: (at: number) => new Date(at).toISOString().slice(11, 16),
  openedAt: Date.UTC(2026, 10, 2, 16, 0),
};

const history: Example[] = [
  {
    component: "HistoryPanel",
    state: "three of four steps done",
    element: () => <HistoryPanel edits={new FakeEdits(STEPS, 3)} {...AT} />,
  },
  {
    component: "HistoryPanel",
    state: "an undo restored only part of a step",
    element: () => {
      const edits = new FakeEdits(STEPS, 2);
      const step = { id: 3, label: "Rotate page 5", pages: [4], at: 0, partial: "undo" as const };
      edits.set({ notice: { step, way: "undo", outcome: "partial" } });
      return <HistoryPanel edits={edits} {...AT} />;
    },
  },
  {
    component: "HistoryPanel",
    state: "no changes yet",
    element: () => <HistoryPanel edits={new FakeEdits()} {...AT} />,
  },
];

/** Two article threads, one with a part on a page the file lacks. */
const THREADS = [
  { title: "Repairs backlog in depth", parts: [{ page: 2 }, { page: 4 }, {}] },
  { parts: [{ page: 7 }] },
];

/** O14's files: a ZUGFeRD invoice's data, a scan a page holds, and a program. */
const FILES: AttachmentData[] = [
  {
    id: "e12.0",
    name: "factur-x.xml",
    description: "Invoice data",
    mime: "text/xml",
    size: 18_432,
    modified: "D:20261027091200Z",
    hasChecksum: true,
    relationship: "data",
    embedded: true,
    holders: [{ kind: "embeddedFiles" }, { kind: "document" }],
  },
  {
    id: "e14.0",
    name: "site-photo.jpg",
    mime: "image/jpeg",
    size: 2_411_520,
    hasChecksum: false,
    relationship: "source",
    embedded: true,
    holders: [{ kind: "page", page: 2 }],
  },
  {
    id: "e16.0",
    name: "setup.exe",
    mime: "application/octet-stream",
    size: 734_003,
    hasChecksum: true,
    relationship: "unspecified",
    embedded: true,
    holders: [{ kind: "embeddedFiles" }],
  },
];

/** The panel's callbacks, none of which the gallery acts on. */
const FILE_ACTIONS: Omit<AttachmentsPanelProps, "files" | "organise" | "selected"> = {
  onSelect: () => undefined,
  pageName: (index) => String(index + 1),
  saveLabel: "Download",
  onSave: () => undefined,
  onEditInOrganise: () => undefined,
  onAdd: () => undefined,
  onChange: () => undefined,
  onDelete: () => undefined,
  onGoToPage: () => undefined,
};

const attachments: Example[] = [
  {
    component: "AttachmentsPanel",
    state: "Read, the invoice data selected",
    element: () => (
      <AttachmentsPanel files={FILES} organise={false} selected="e12.0" checksum="matches" {...FILE_ACTIONS} />
    ),
  },
  {
    component: "AttachmentsPanel",
    state: "Organise, the invoice data selected",
    element: () => <AttachmentsPanel files={FILES} organise selected="e12.0" checksum="matches" {...FILE_ACTIONS} />,
  },
  {
    component: "AttachmentsPanel",
    state: "Organise, a file whose permissions forbid changing its content",
    element: () => (
      <AttachmentsPanel
        files={FILES}
        organise
        selected="e12.0"
        checksum="matches"
        locked={forbiddenReason(["edit"], "edit")}
        {...FILE_ACTIONS}
      />
    ),
  },
  {
    component: "AttachmentsPanel",
    state: "Organise, no files",
    element: () => <AttachmentsPanel files={[]} organise selected={undefined} {...FILE_ACTIONS} />,
  },
  {
    component: "AttachmentsPanel",
    state: "a checksum that doesn't match",
    element: () => (
      <AttachmentsPanel files={FILES} organise={false} selected="e12.0" checksum="mismatch" {...FILE_ACTIONS} />
    ),
  },
  {
    component: "AttachmentsPanel",
    state: "a program selected, with its warning badge",
    element: () => (
      <AttachmentsPanel files={FILES} organise={false} selected="e16.0" checksum="absent" {...FILE_ACTIONS} />
    ),
  },
  {
    component: "AttachmentsPanel",
    state: "a file too large to read here",
    element: () => (
      <AttachmentsPanel files={FILES} organise={false} selected="e14.0" tooLarge="64 MiB" {...FILE_ACTIONS} />
    ),
  },
];

const threads: Example[] = [
  {
    component: "ThreadsPanel",
    state: "following the first thread, its second part current",
    element: () => (
      <ThreadsPanel
        threads={THREADS}
        current={{ thread: 0, part: 1 }}
        pageName={(index) => String(index + 1)}
        step={(direction) => stepThreadPart(THREADS, { thread: 0, part: 1 }, direction)}
        onGo={() => undefined}
      />
    ),
  },
];

/** O11's bookmarks: one styled red and bold, one nested, one that goes to a name. */
const BOOKMARKS: BookmarkItem[] = [
  { id: "o4.0", title: "Chair's summary", page: "2", bold: true, color: "#c00000", children: [] },
  {
    id: "o5.0",
    title: "Repairs backlog",
    page: "5",
    open: true,
    children: [{ id: "o6.0", title: "By region", page: "6", children: [] }],
  },
  { id: "o7.0", title: "Surveyor capacity", destinationName: "surveyor-capacity", children: [] },
];

/** The editor's callbacks, none of which the gallery acts on. */
const BOOKMARK_ACTIONS = {
  apple: false,
  onNavigate: () => undefined,
  onAdd: () => undefined,
  onRename: () => undefined,
  onMove: () => undefined,
  onDelete: () => undefined,
  onStyle: () => undefined,
  onShowChildren: () => undefined,
  onUseCurrentView: () => undefined,
  onNamedDestinations: () => undefined,
};

const bookmarks: Example[] = [
  {
    component: "BookmarkEditor",
    state: "three bookmarks, one nested",
    element: () => <BookmarkEditor items={BOOKMARKS} current="o5.0" {...BOOKMARK_ACTIONS} />,
  },
  {
    component: "BookmarkEditor",
    state: "an outline the first edit rebuilt",
    element: () => <BookmarkEditor items={BOOKMARKS} repaired {...BOOKMARK_ACTIONS} />,
  },
  {
    component: "BookmarkEditor",
    state: "no bookmarks yet",
    element: () => <BookmarkEditor items={[]} {...BOOKMARK_ACTIONS} />,
  },
  {
    component: "BookmarkEditor",
    state: "a file whose permissions forbid changing its bookmarks",
    element: () => (
      <BookmarkEditor items={BOOKMARKS} locked={bookmarkWords("bookmarks.forbidden")} {...BOOKMARK_ACTIONS} />
    ),
  },
];

/** The link editor's handlers, which the examples never call. */
const LINK_ACTIONS = {
  pageCount: 12,
  names: ["chapter-2", "summary"],
  onGoal: () => undefined,
  onContents: () => undefined,
  onDelete: () => undefined,
  checkAddress: (address: string) => ({ ok: true, address }) as const,
};

const links: Example[] = [
  {
    component: "LinkEditor",
    state: "a link on text to a page",
    element: () => (
      <LinkEditor
        text="full report"
        goal={{ kind: "page", page: 4 }}
        contents="The full report"
        onFollow={() => undefined}
        {...LINK_ACTIONS}
      />
    ),
  },
  {
    component: "LinkEditor",
    state: "a new drawn link with nowhere to go yet",
    element: () => <LinkEditor drawn goal={undefined} contents="" {...LINK_ACTIONS} />,
  },
  {
    component: "LinkEditor",
    state: "a link read from a file that runs a script",
    element: () => <LinkEditor goal={{ kind: "script", action: "JavaScript" }} contents="" {...LINK_ACTIONS} />,
  },
];

const CERTIFICATION = { kind: "certification", field: "f7.0" };
const APPROVAL = { kind: "approval", field: "f9.0" };

function savePlan(constraint: SavePlanSlice["constraint"]): SavePlanSlice {
  const signed = constraint === "appendOnly" || constraint === "conflict";
  return {
    constraint,
    signatures: signed ? [CERTIFICATION, APPROVAL] : [],
    wouldInvalidate: constraint === "conflict" ? [CERTIFICATION, APPROVAL] : [],
  };
}

/** The strip under the top bar (O02) in each way a file saves that isn't plain. */
const saveStrip: Example[] = [
  {
    component: "SaveStrip",
    state: "signed: changes go after the signature",
    element: () => <SaveStrip plan={savePlan("appendOnly")} />,
  },
  {
    component: "SaveStrip",
    state: "the save rewrites the file",
    element: () => <SaveStrip plan={savePlan("requiresRewrite")} />,
  },
  {
    component: "SaveStrip",
    state: "the save would invalidate the certification",
    element: () => <SaveStrip plan={savePlan("conflict")} />,
  },
];

/** The claims a tagged PDF/A and PDF/UA file makes, with a figure that has lost its alternative text. */
const BROKEN_CLAIMS: ClaimsView = {
  names: { pdfa: "PDF/A-2b", pdfua: "PDF/UA-1" },
  issues: [
    {
      claim: "pdfua",
      code: "figure-without-alt",
      message: "an image an edit replaced is a figure without alternative text",
      needsAlt: true,
    },
  ],
};

/** A07: the strip, the status bar's badge and Check before saving. */
const claims: Example[] = [
  {
    component: "ClaimsStrip",
    state: "an image without alternative text would break the PDF/UA claim",
    element: () => <ClaimsStrip claims={BROKEN_CLAIMS} onDetails={noop} onAddAlt={noop} />,
  },
  {
    component: "ClaimBadges",
    state: "one issue against PDF/UA-1",
    element: () => <ClaimBadges claims={BROKEN_CLAIMS} onPress={noop} />,
  },
  {
    component: "ClaimsCheckDialog",
    state: "a save waits: PDF/A still holds, PDF/UA has one issue",
    element: () => <ClaimsCheckDialog claims={BROKEN_CLAIMS} open saving onAnswer={noop} />,
  },
  {
    component: "ClaimsCheckDialog",
    state: "opened from the strip, no save waiting",
    element: () => <ClaimsCheckDialog claims={BROKEN_CLAIMS} open saving={false} onAnswer={noop} />,
  },
];

const findResults: Example[] = [
  {
    component: "FindResults",
    state: "results, the second current",
    element: () => {
      const find = new FakeFind({ query: "repairs", total: 3, current: 1, searched: 24 });
      find.list = RESULTS;
      return <FindResults find={find} heading={resultHeading} />;
    },
  },
  {
    component: "FindResults",
    state: "no matches, Whole words on",
    element: () => (
      <FindResults
        find={new FakeFind({ query: "backlogs", searched: 24, options: { wholeWords: true } })}
        heading={resultHeading}
      />
    ),
  },
];

const topBar: Example[] = [
  {
    component: "ReaderTopBar",
    state: "a document open",
    element: () => {
      const reader = holding({ phase: "open", file, pageCount: 24, mode: "select" });
      const viewer = new FakeViewer();
      return (
        <WithCommands reader={reader} viewer={viewer} actions={SHELL}>
          <ReaderTopBar reader={reader} viewer={viewer} keys="other" sidebarOpen more={MORE} />
        </WithCommands>
      );
    },
  },
  {
    component: "ReaderTopBar",
    state: "a document open, with the × that closes it (the web, R19)",
    element: () => {
      const reader = holding({ phase: "open", file, pageCount: 24, mode: "select" });
      const viewer = new FakeViewer();
      return (
        <WithCommands reader={reader} viewer={viewer} actions={{ ...SHELL, "file.close": noop }}>
          <ReaderTopBar reader={reader} viewer={viewer} keys="other" sidebarOpen more={MORE} />
        </WithCommands>
      );
    },
  },
  {
    component: "EditArea",
    state: "the editor's top bar: two unsaved changes, one to redo",
    element: () => {
      const reader = holding({ phase: "open", file, pageCount: 24, mode: "select" });
      const viewer = new FakeViewer();
      const edits = new FakeEdits(["Rotate page 5", "Rotate page 2", "Change the title"], 2);
      return (
        <WithCommands reader={reader} viewer={viewer} actions={SHELL} edits={edits}>
          <ReaderTopBar
            reader={reader}
            viewer={viewer}
            keys="other"
            sidebarOpen
            editArea={<EditArea edits={edits} keys="other" />}
            more={MORE}
          />
        </WithCommands>
      );
    },
  },
  {
    component: "SaveButton",
    state: "the top bar's last control, with two unsaved changes",
    element: () => {
      const reader = holding({ phase: "open", file, pageCount: 24, mode: "select" });
      const viewer = new FakeViewer();
      const edits = new FakeEdits(["Rotate page 5", "Rotate page 2", "Change the title"], 2);
      return (
        <WithCommands reader={reader} viewer={viewer} actions={SHELL} edits={edits}>
          <ReaderTopBar
            reader={reader}
            viewer={viewer}
            keys="other"
            sidebarOpen
            editArea={<EditArea edits={edits} keys="other" />}
            save={<SaveButton keys="other" />}
            more={MORE}
          />
        </WithCommands>
      );
    },
  },
  {
    component: "ReaderTopBar",
    state: "after a jump: Back to page 2",
    element: () => {
      const reader = holding({ phase: "open", file, pageCount: 24, mode: "select" });
      const viewer = new FakeViewer({ currentPage: 10 });
      return (
        <WithCommands reader={reader} viewer={viewer} actions={{ ...SHELL, "nav.back": noop, "nav.forward": noop }}>
          <ReaderTopBar
            reader={reader}
            viewer={viewer}
            keys="other"
            sidebarOpen
            history={{ back: "2", forward: undefined }}
            more={MORE}
          />
        </WithCommands>
      );
    },
  },
  {
    component: "ReaderTopBar",
    state: "locked",
    element: () => {
      const reader = holding({ phase: "needs-password", file, wrong: false });
      return (
        <WithCommands reader={reader}>
          <ReaderTopBar reader={reader} keys="other" more={MORE} />
        </WithCommands>
      );
    },
  },
  {
    component: "ReaderTopBar",
    state: "no document",
    element: () => {
      const reader = holding({ phase: "empty" });
      return (
        <WithCommands reader={reader}>
          <ReaderTopBar reader={reader} keys="other" more={MORE} />
        </WithCommands>
      );
    },
  },
  {
    component: "PageInput",
    state: "a page label and its position",
    element: () => {
      const viewer = new FakeViewer({ currentPage: 21 });
      return (
        <WithCommands viewer={viewer} labels={LABELS}>
          <PageInput viewer={viewer} labels={LABELS} />
        </WithCommands>
      );
    },
  },
  {
    component: "ZoomControl",
    state: "at 110%",
    element: () => {
      const viewer = new FakeViewer();
      return (
        <WithCommands viewer={viewer}>
          <ZoomControl viewer={viewer} keys="other" />
        </WithCommands>
      );
    },
  },
  {
    component: "ZoomControl",
    state: "at the largest zoom",
    element: () => {
      const viewer = new FakeViewer({ percent: 800 });
      return (
        <WithCommands viewer={viewer}>
          <ZoomControl viewer={viewer} keys="other" />
        </WithCommands>
      );
    },
  },
];

const repairs: Example[] = [
  {
    component: "WholeFileDownload",
    state: "62% of a known size",
    element: () => <WholeFileDownload loaded={29.8 * 1024 * 1024} total={48 * 1024 * 1024} onCancel={noop} />,
  },
  {
    component: "RepairDetails",
    state: "repairs and a feature not run",
    element: () => (
      <RepairDetails
        fileName="Q3-board-report.pdf"
        repairs={[{ code: "xref-repaired" }, { code: "stream-length-recovered", pages: [3, 4, 9] }]}
        notRun={["This file contains JavaScript. Lamina PDF never runs it."]}
        onClose={noop}
        onCopy={noop}
      />
    ),
  },
  {
    component: "OpenFailure",
    state: "missing root",
    element: () => (
      <OpenFailure
        error={{ code: "missing-root", message: "" }}
        detail="1.8 MB read"
        onTryAnother={noop}
        onCopy={noop}
      />
    ),
  },
  {
    component: "RemoteFailure",
    state: "site blocks reading",
    element: () => (
      <RemoteFailure
        reason="cors"
        url="https://files.example.org/reports/Q3-board-report.pdf"
        onRetry={noop}
        onChooseFile={noop}
      />
    ),
  },
  {
    component: "RemoteFailure",
    state: "the address is a web page",
    element: () => (
      <RemoteFailure
        reason="web-page"
        url="https://files.example.org/reports/Q3-board-report"
        onChooseFile={noop}
        onHome={noop}
      />
    ),
  },
  {
    component: "RemoteFailure",
    state: "the file isn't a PDF",
    element: () => (
      <RemoteFailure
        reason="not-pdf"
        url="https://files.example.org/reports/Q3-board-report.pdf"
        onChooseFile={noop}
        onHome={noop}
      />
    ),
  },
  {
    component: "RemoteFailure",
    state: "unencoded link",
    element: () => <RemoteFailure reason="not-encoded" onChooseFile={noop} onHome={noop} />,
  },
  {
    component: "OfflineNotice",
    state: "offline",
    element: () => <OfflineNotice onDismiss={noop} />,
  },
  {
    component: "RestoreNotice",
    state: "eight tabs, one file not found",
    element: () => <RestoreNotice tabs={8} missing={1} onShowMissing={noop} onDismiss={noop} />,
  },
  {
    component: "RestoreNotice",
    state: "every file found",
    element: () => <RestoreNotice tabs={3} missing={0} onShowMissing={noop} onDismiss={noop} />,
  },
  {
    component: "CrashNotice",
    state: "the document view restarted (S08), the report question not yet asked",
    element: () => <CrashNotice onSend={noop} onViewReport={noop} onDismiss={noop} />,
  },
  {
    component: "RecentList",
    state: "three files",
    element: () => (
      <RecentList
        entries={[
          {
            id: "a",
            name: "Q3-board-report.pdf",
            size: 1_262_480,
            lastOpened: 1_793_000_000_000,
            pages: 24,
            hasHandle: true,
          },
          {
            id: "b",
            name: "Tenant-survey-2026.pdf",
            size: 412_000,
            lastOpened: 1_792_900_000_000,
            pages: 6,
            hasHandle: true,
          },
          { id: "c", name: "Asset-register-summary.pdf", size: 88_000, lastOpened: 1_792_800_000_000, pages: 3 },
        ]}
        stoppedAt={new Map([["b", 3]])}
        onOpen={noop}
        onClear={noop}
        locale="en-GB"
      />
    ),
  },
  {
    component: "RecentList",
    state: "a file the file picker must find again, with Remove",
    element: () => (
      <RecentList
        entries={[
          {
            id: "a",
            name: "Q3-board-report.pdf",
            size: 1_262_480,
            lastOpened: 1_793_000_000_000,
            pages: 24,
            hasHandle: true,
          },
          {
            id: "c",
            name: "Asset-register-summary.pdf",
            size: 88_000,
            lastOpened: 1_792_800_000_000,
            pages: 3,
            hasHandle: false,
          },
        ]}
        onOpen={noop}
        onRemove={noop}
        onClear={noop}
        locale="en-GB"
      />
    ),
  },
  {
    component: "RecentList",
    // Only the document to continue, so the page shows one Recent list (the state above).
    state: "continue reading",
    element: () => {
      const report = {
        id: "a",
        name: "Q3-board-report.pdf",
        size: 1_262_480,
        lastOpened: 1_793_000_000_000,
        pages: 24,
      };
      return (
        <RecentList
          entries={[report]}
          continueReading={{ entry: report, page: 11, pageCount: 24 }}
          onOpen={noop}
          onClear={noop}
          locale="en-GB"
        />
      );
    },
  },
  {
    component: "SessionNetworkPanel",
    state: "direct build with requests",
    element: () => (
      <SessionNetworkPanel
        storeBuild={false}
        entries={[
          { kind: "update-check", host: "updates.laminapdf.com", timeMs: 1_700_000_000_000, outcome: "ok", bytes: 0 },
          {
            kind: "update-download",
            host: "updates.laminapdf.com",
            timeMs: 1_700_000_060_000,
            outcome: "ok",
            bytes: 48_000_000,
          },
        ]}
        updatesOn
        crashReportsOn={false}
        onClose={noop}
        onCopy={noop}
      />
    ),
  },
  {
    component: "SessionNetworkPanel",
    state: "Mac App Store build",
    element: () => (
      <SessionNetworkPanel
        storeBuild
        entries={[]}
        updatesOn={false}
        crashReportsOn={false}
        onClose={noop}
        onCopy={noop}
      />
    ),
  },
  {
    component: "NetworkActivityPanel",
    state: "file from a link",
    element: () => (
      <NetworkActivityPanel
        since="09:12"
        documentRequests={5}
        documentRows={[{ origin: "https://files.example.org", requests: 5, bytes: 327_680, unexpected: false }]}
        appRequests={11}
        appRows={[{ purpose: "webassembly", requests: 3, bytes: 4_812_000 }]}
        blocked={[]}
        fileHost="files.example.org"
        feeds={{ page: true, worker: true, serviceWorker: false }}
        onClose={noop}
        onCopy={noop}
      />
    ),
  },
];

/** A reflowed report: a heading, paragraphs, a figure kept as a crop, a list and a quote. */
const READER_BLOCKS = [
  { kind: "heading", level: 1, text: "Repairs backlog, third quarter", page: 2 },
  {
    kind: "paragraph",
    text: "Open repairs fell by a fifth over the quarter, most of them in the north and east, where two new crews started in July.",
    page: 2,
  },
  { kind: "figure", text: "", alt: "A bar chart of open repairs by region, falling in every region", page: 2 },
  { kind: "caption", text: "Figure 2. Open repairs by region at the end of each month.", page: 2 },
  { kind: "list-item", marker: "•", depth: 0, text: "North: 112 open, down from 150.", page: 2 },
  { kind: "list-item", marker: "•", depth: 0, text: "East: 87 open, down from 109.", page: 2 },
  { kind: "quote", text: "The new crews cleared the oldest jobs first, as the board asked.", page: 3 },
] as const;

/** The same report read from its layout: a page shown as its image after the reflowed text. */
const APPROXIMATE_BLOCKS = [
  ...READER_BLOCKS.slice(0, 4),
  { kind: "page-image", why: "uncertain", text: "", page: 3 },
] as const;

/** A crop as the app draws it: a block of the page's paper. */
const crop = () => <span className="paper-skeleton" aria-hidden="true" />;

const readerMode: Example[] = [
  {
    component: "ReaderView",
    state: "from the document's tags",
    element: () => (
      <ReaderView
        content={{ status: "ready", blocks: READER_BLOCKS, lang: "en" }}
        settings={DEFAULT_READER_SETTINGS}
        pageName="3"
        onBack={noop}
        renderCrop={crop}
      />
    ),
  },
  {
    component: "ReaderView",
    state: "approximate",
    element: () => (
      <ReaderView
        content={{ status: "ready", blocks: APPROXIMATE_BLOCKS, lang: "en", approximate: "untagged" }}
        settings={DEFAULT_READER_SETTINGS}
        pageName="3"
        onBack={noop}
        renderCrop={crop}
        onViewOriginal={noop}
        onOpenPage={noop}
      />
    ),
  },
  {
    component: "ReaderView",
    state: "not available",
    element: () => (
      <ReaderView
        content={{ status: "unavailable" }}
        settings={DEFAULT_READER_SETTINGS}
        pageName="3"
        onBack={noop}
        renderCrop={crop}
      />
    ),
  },
  {
    component: "ReaderSettingsPanel",
    state: "larger text, loose",
    element: () => (
      <ReaderSettingsPanel
        settings={{ textSize: 24, lineSpacing: "loose", lineLength: "narrow" }}
        onChange={noop}
        onClose={noop}
      />
    ),
  },
];

/** Every example, grouped as the design language's §7 orders the components. */
/** A two-level outline with labelled pages (the outline tree's states). */
const OUTLINE: readonly OutlineTreeItem[] = [
  { id: "0", title: "Summary", page: "i", children: [] },
  {
    id: "1",
    title: "2. Repairs backlog",
    page: "3",
    open: true,
    children: [
      { id: "1.0", title: "Open repairs by region", page: "3", children: [] },
      { id: "1.1", title: "Closed this quarter", page: "4", children: [] },
    ],
  },
  { id: "2", title: "3. Budget", page: "7", children: [{ id: "2.0", title: "Capital", page: "8", children: [] }] },
];

/** Six pages of the Organise grid: letter pages, one landscape, labelled by number. */
const GRID_PAGES = [1, 2, 3, 4, 5, 6].map((n) => ({
  id: `p${n}.0`,
  label: String(n),
  width: n === 4 ? 792 : 612,
  height: n === 4 ? 612 : 792,
  drawn: "0",
}));

/** The grid's handlers, which the examples never call (its pictures stay white). */
const GRID_ACTIONS = {
  "aria-label": "Pages",
  draw: async () => undefined,
  onSelectionChange: noop,
  onMove: noop,
  onCommand: noop,
  onOpen: noop,
  menu: [],
  onMenuAction: noop,
  platform: "other" as const,
};

/** The Organise mode's handlers for its page commands, so its toolbar's buttons are enabled. */
const ORGANISE_ACTIONS = Object.fromEntries(
  [
    "pages.insert-blank",
    "pages.delete",
    "pages.duplicate",
    "pages.reverse",
    "pages.move-to",
    "pages.select-all",
    "pages.rotate-left",
    "pages.rotate-right",
  ].map((id) => [id, noop]),
);

const organise: Example[] = [
  {
    component: "PageGrid",
    state: "two pages selected, one landscape",
    element: () => (
      <div style={{ blockSize: 480 }}>
        <PageGrid pages={GRID_PAGES} selected={new Set(["p2.0", "p3.0"])} {...GRID_ACTIONS} />
      </div>
    ),
  },
  {
    component: "PageGrid",
    state: "nothing selected, larger thumbnails",
    element: () => (
      <div style={{ blockSize: 480 }}>
        <PageGrid pages={GRID_PAGES} selected={new Set()} scale={1.25} {...GRID_ACTIONS} />
      </div>
    ),
  },
  {
    component: "OrganiseToolbar",
    state: "two pages selected",
    element: () => (
      <WithCommands edits={new FakeEdits()} organise actions={ORGANISE_ACTIONS}>
        <OrganiseToolbar note="2 pages selected" scale={1} onScale={noop} platform="other" />
      </WithCommands>
    ),
  },
];

/** The Comment mode's handlers for its tools, so its toolbar's tools are enabled. */
const COMMENT_ACTIONS = Object.fromEntries(
  [
    "comment.select",
    "comment.highlight",
    "comment.underline",
    "comment.strike",
    "comment.caret",
    "comment.note",
    "comment.text-box",
    "comment.callout",
    "comment.typewriter",
    "comment.ink",
    "comment.shape",
    "comment.highlighter",
    "comment.eraser",
    "comment.lasso",
    "comment.draw-with-finger",
    "comment.done",
    "comments.previous",
    "comments.next",
  ].map((id) => [id, noop]),
);

/** The swatches of a colour family, named and coloured as Comment mode gives them. */
const FILLS = FILL_COLOURS.map((id) => ({ id, label: id, color: `annotation-${id}` as const }));
const LINES = LINE_COLOURS.map((id) => ({ id, label: id, color: `content-line-${id}` as const }));

/** The touch bars' options for a pen: four colours, three widths, Medium chosen. */
const PEN_OPTIONS = {
  colours: LINES.slice(0, 4),
  colour: "blue" as const,
  onColour: noop,
  widths: [1.5, 3, 5] as const,
  width: 3,
  onWidth: noop,
};

/** A choice in the inspector, set to `value`. */
const choice = <T,>(value: T | undefined) => ({ value, onChange: noop });

/** What every inspector shows. */
const INSPECTED: Pick<AnnotationInspectorProps, "onDelete" | "opacity"> = { onDelete: noop, opacity: choice(100) };

/** A thread as the Comments panel shows it (C04). */
const THREAD: CommentThreadItem = {
  id: "a10.0",
  kindLabel: "Highlight",
  colour: "rgb(100% 85% 30%)",
  author: "R. Osei",
  when: "29 Oct 2026, 09:12",
  status: "accepted",
  statusBy: "A. Mensah",
  checked: false,
  quoted: "West is lowest because the July teams started there.",
  note: "Check the total",
  replies: [{ id: "a12.0", author: "A. Mensah", when: "29 Oct 2026, 10:01", text: "Moved the west team" }],
};

/** What every Comments panel example shares. */
const PANEL: CommentsPanelProps = {
  total: 3,
  open: 2,
  groups: [
    { title: "Page 3", threads: [THREAD, { ...THREAD, id: "a14.0", status: "open", replies: [], note: "Sign here" }] },
  ],
  query: "",
  onQuery: noop,
  sort: "page",
  onSort: noop,
  filters: [
    {
      id: "status",
      label: "Status",
      options: [
        { id: "open", label: "Open", count: 2, on: false },
        { id: "accepted", label: "Accepted", count: 1, on: false },
      ],
    },
  ],
  onFilter: noop,
  onClearFilters: noop,
  expanded: undefined,
  focus: undefined,
  onGo: noop,
  actions: { onReply: noop, onStatus: noop, onChecked: noop },
  selected: new Set(),
  onSelect: noop,
  onSetStatus: noop,
  onDelete: noop,
  broken: false,
  onClose: noop,
};

const comment: Example[] = [
  {
    component: "CommentsPanel",
    state: "threads by page, one open",
    element: () => <CommentsPanel {...PANEL} expanded="a10.0" />,
  },
  {
    component: "CommentsPanel",
    state: "two ticked, with the bulk footer and the broken-thread notice",
    element: () => <CommentsPanel {...PANEL} selected={new Set(["a10.0", "a14.0"])} broken />,
  },
  {
    component: "CommentsPanel",
    state: "a file without comments",
    element: () => <CommentsPanel {...PANEL} total={0} open={0} groups={[]} />,
  },
  {
    component: "CommentThreadDetail",
    state: "the phone sheet's thread: replies, Reply, Mark as checked and Status",
    element: () => <CommentThreadDetail thread={THREAD} actions={PANEL.actions} />,
  },
  {
    component: "CommentThreadSummary",
    state: "the phone sheet's thread heading: type, author, time, status and quoted text",
    element: () => <CommentThreadSummary thread={THREAD} />,
  },
  {
    component: "AnnotateBar",
    state: "the phone's Pen on, with its colours and widths above",
    element: () => (
      <WithCommands edits={new FakeEdits()} comment actions={COMMENT_ACTIONS}>
        <AnnotateBar tool="ink" options={PEN_OPTIONS} />
      </WithCommands>
    ),
  },
  {
    component: "AnnotateBar",
    state: "the Eraser on, which takes no options",
    element: () => (
      <WithCommands edits={new FakeEdits()} comment actions={COMMENT_ACTIONS}>
        <AnnotateBar tool="eraser" options={{ ...PEN_OPTIONS, colours: [], widths: undefined }} />
      </WithCommands>
    ),
  },
  {
    component: "OptionsStrip",
    state: "a pen's colours and widths",
    element: () => <OptionsStrip {...PEN_OPTIONS} />,
  },
  {
    component: "ToolShelf",
    state: "the tablet's Pen on, Draw with finger off",
    element: () => (
      <WithCommands edits={new FakeEdits()} comment actions={COMMENT_ACTIONS}>
        <ToolShelf tool="ink" options={PEN_OPTIONS} drawWithFinger={false} onDrawWithFinger={noop} />
      </WithCommands>
    ),
  },
  {
    component: "ToolShelf",
    state: "the Lasso on, Draw with finger on",
    element: () => (
      <WithCommands edits={new FakeEdits()} comment actions={COMMENT_ACTIONS}>
        <ToolShelf
          tool="lasso"
          options={{ ...PEN_OPTIONS, colours: [], widths: undefined }}
          drawWithFinger
          onDrawWithFinger={noop}
        />
      </WithCommands>
    ),
  },
  {
    component: "CommentToolbar",
    state: "Ink on, with its colour and width",
    element: () => (
      <WithCommands edits={new FakeEdits()} comment actions={COMMENT_ACTIONS}>
        <CommentToolbar
          tool="ink"
          shape="rectangle"
          text="textBox"
          colours={LINES}
          colour="blue"
          onColour={noop}
          width={2}
          onWidth={noop}
          count={2}
          hint="Drag to draw"
        />
      </WithCommands>
    ),
  },
  {
    component: "CommentToolbar",
    state: "Select on, with the page's count",
    element: () => (
      <WithCommands edits={new FakeEdits()} comment actions={COMMENT_ACTIONS}>
        <CommentToolbar
          tool="select"
          shape="ellipse"
          text="textBox"
          colours={[]}
          colour={undefined}
          onColour={noop}
          width={undefined}
          onWidth={noop}
          count={2}
          hint="Click a comment to select it"
        />
      </WithCommands>
    ),
  },
  {
    component: "CommentToolbar",
    state: "Underline last used, the second of four comments selected",
    element: () => (
      <WithCommands edits={new FakeEdits()} comment actions={COMMENT_ACTIONS}>
        <CommentToolbar
          tool="select"
          shape="rectangle"
          text="textBox"
          markup="underline"
          place={{ number: 2, total: 4 }}
          colours={[]}
          colour={undefined}
          onColour={noop}
          width={undefined}
          onWidth={noop}
          count={2}
          hint="Click a comment to select it"
          panelOpen={false}
        />
      </WithCommands>
    ),
  },
  {
    component: "AnnotationInspector",
    state: "a rectangle",
    element: () => (
      <AnnotationInspector
        {...INSPECTED}
        title="Rectangle"
        context="Page 3"
        colourLabel="Line colour"
        colours={LINES}
        colour={choice("blue" as const)}
        fill={{ colours: FILLS, ...choice("none" as const) }}
        width={choice(1.5)}
        border={choice("cloudy" as const)}
        cloudy
        note={{ value: "West is lowest because the July teams started there.", onCommit: noop }}
        author="R. Osei · 29 Oct 2026, 09:12"
        onChangeAuthor={noop}
        deleteLabel="Delete rectangle"
      />
    ),
  },
  {
    component: "AnnotationInspector",
    state: "a note",
    element: () => (
      <AnnotationInspector
        {...INSPECTED}
        title="Note"
        context="Page 1"
        colourLabel="Colour"
        colours={FILLS}
        colour={choice("yellow" as const)}
        note={{ value: "Check this figure", onCommit: noop }}
        author="Ada · 16 Nov 2026, 22:52"
        onChangeAuthor={noop}
        deleteLabel="Delete note"
      />
    ),
  },
  {
    component: "AnnotationInspector",
    state: "three comments selected",
    element: () => (
      <AnnotationInspector
        onDelete={noop}
        opacity={choice<number>(undefined)}
        title="3 comments"
        colourLabel="Colour"
        colours={LINES}
        colour={choice<"blue">(undefined)}
        deleteLabel="Delete 3 comments"
      />
    ),
  },
];

/** Fill & Sign's handlers for its toolbar's commands, so its buttons are enabled. */
const FORM_ACTIONS = Object.fromEntries(
  [
    "form.focus-next-field",
    "form.focus-previous-field",
    "form.toggle-field-highlight",
    "form.add-text",
    "form.add-check",
    "form.add-date",
    "form.import-data",
    "form.export-data",
    "form.reset-fields",
    "form.flatten-fields",
  ].map((id) => [id, noop]),
);

/** A form's rows in the Fields tab: filled, required and locked. */
/** A repair request a button would send: three fields, one empty. */
const SUBMIT: SubmitPlan = {
  button: "Send request",
  to: { scheme: "https://", host: "repairs.northwind-housing.example", path: "/requests" },
  format: "html",
  fields: [
    { name: "Full name", value: "Ada Lovelace" },
    { name: "Unit number", value: "4B" },
    { name: "Describe the problem", value: "" },
  ],
  emptyRequired: [],
};

const FIELD_ROWS = [
  { widget: "w1", field: "f1", page: 0, label: "Your name", filled: true, required: true },
  { widget: "w2", field: "f2", page: 0, label: "Address", filled: false, required: true },
  {
    widget: "w3",
    field: "f3",
    page: 0,
    label: "Agree",
    filled: false,
    required: false,
    locked: "Locked by the signature in “Sig1”",
  },
  { widget: "w4", field: "f4", page: 1, label: "Notes", filled: false, required: false },
];

/** Fill & Sign (P01): its toolbar, the Fields tab and the question before a locked field changes. */
const forms: Example[] = [
  {
    component: "FormToolbar",
    state: "fields highlighted, one of two required fields filled",
    element: () => (
      <WithCommands edits={new FakeEdits()} form actions={FORM_ACTIONS}>
        <FormToolbar highlight required={{ filled: 1, total: 2 }} place={{ number: 3, total: 12 }} />
      </WithCommands>
    ),
  },
  {
    component: "FormToolbar",
    state: "no field focused yet",
    element: () => (
      <WithCommands edits={new FakeEdits()} form actions={FORM_ACTIONS}>
        <FormToolbar highlight={false} required={undefined} place={{ number: undefined, total: 12 }} />
      </WithCommands>
    ),
  },
  {
    component: "FormToolbar",
    state: "a file without form fields",
    element: () => (
      <WithCommands edits={new FakeEdits()} form actions={FORM_ACTIONS}>
        <FormToolbar highlight={false} required={undefined} hasFields={false} place={{ number: undefined, total: 0 }} />
      </WithCommands>
    ),
  },
  {
    component: "FieldsPanel",
    state: "page 1 open, a field focused and one locked",
    element: () => (
      <FieldsPanel rows={FIELD_ROWS} current="f1" page={0} pageName={(i) => String(i + 1)} onFocus={noop} />
    ),
  },
  {
    component: "FieldsPanel",
    state: "no fields",
    element: () => (
      <FieldsPanel rows={[]} current={undefined} page={0} pageName={(i) => String(i + 1)} onFocus={noop} />
    ),
  },
  {
    component: "FieldsPanel",
    state: "a dynamic XFA form with nothing to fill",
    element: () => (
      <FieldsPanel rows={[]} current={undefined} page={0} pageName={(i) => String(i + 1)} onFocus={noop} xfa />
    ),
  },
  {
    component: "XfaNotice",
    state: "a dynamic form that needs Adobe's apps",
    element: () => <XfaNotice kind="dynamic" />,
  },
  {
    component: "XfaNotice",
    state: "a static form that loses its XFA version on the first change",
    element: () => <XfaNotice kind="static" />,
  },
  {
    component: "XfaNotice",
    state: "a static form in a signed file, which keeps its XFA version",
    element: () => <XfaNotice kind="signed" />,
  },
  {
    component: "XfaNotice",
    state: "the XFA version removed, with Undo",
    element: () => <XfaNotice kind="removed" onUndo={noop} />,
  },
  {
    component: "SubmitFormDialog",
    state: "asking before anything is sent",
    element: () => <SubmitFormDialog plan={SUBMIT} onSend={noop} onCancel={noop} onExport={noop} />,
  },
  {
    component: "SubmitFormDialog",
    state: "sending",
    element: () => <SubmitFormDialog plan={SUBMIT} sending onSend={noop} onCancel={noop} onExport={noop} />,
  },
  {
    component: "SubmitFormDialog",
    state: "an address that isn't https",
    element: () => (
      <SubmitFormDialog
        plan={{ ...SUBMIT, to: { scheme: "http://", host: "repairs.northwind-housing.example", path: "/requests" } }}
        problem={{ kind: "insecure" }}
        onSend={noop}
        onCancel={noop}
        onExport={noop}
      />
    ),
  },
  {
    component: "SubmitFormDialog",
    state: "a button that would send the whole PDF",
    element: () => (
      <SubmitFormDialog
        plan={{ ...SUBMIT, fields: [] }}
        problem={{ kind: "pdf" }}
        onSend={noop}
        onCancel={noop}
        onExport={noop}
      />
    ),
  },
  {
    component: "SubmitFormDialog",
    state: "a server that doesn't accept a send from a web page",
    element: () => (
      <SubmitFormDialog
        plan={SUBMIT}
        problem={{ kind: "blocked", mayHaveSent: false }}
        onSend={noop}
        onCancel={noop}
        onExport={noop}
      />
    ),
  },
  {
    component: "SubmitFormDialog",
    state: "a plain form post the server may have received",
    element: () => (
      <SubmitFormDialog
        plan={SUBMIT}
        problem={{ kind: "blocked", mayHaveSent: true }}
        onSend={noop}
        onCancel={noop}
        onExport={noop}
      />
    ),
  },
  {
    component: "SubmitFormDialog",
    state: "no answer in time",
    element: () => (
      <SubmitFormDialog plan={SUBMIT} problem={{ kind: "timeout" }} onSend={noop} onCancel={noop} onExport={noop} />
    ),
  },
  {
    component: "SubmitFormDialog",
    state: "no connection",
    element: () => (
      <SubmitFormDialog
        plan={SUBMIT}
        problem={{ kind: "unreachable", mayHaveSent: false }}
        onSend={noop}
        onCancel={noop}
        onExport={noop}
      />
    ),
  },
  {
    component: "SubmitFormDialog",
    state: "a server error",
    element: () => (
      <SubmitFormDialog
        plan={SUBMIT}
        problem={{ kind: "status", status: 503 }}
        onSend={noop}
        onCancel={noop}
        onExport={noop}
      />
    ),
  },
  {
    component: "SubmitFormDialog",
    state: "required fields still empty",
    element: () => (
      <SubmitFormDialog
        plan={{ ...SUBMIT, emptyRequired: ["Full name", "Unit number"] }}
        onSend={noop}
        onCancel={noop}
        onExport={noop}
      />
    ),
  },
  {
    component: "FieldConflictDialog",
    state: "a locked field",
    element: () => <FieldConflictDialog question={{ field: "Your name", kind: "locked" }} onAnswer={noop} />,
  },
  {
    component: "FieldsPanel",
    state: "an import left names out",
    element: () => (
      <FieldsPanel
        rows={FIELD_ROWS}
        current={undefined}
        page={0}
        pageName={(i) => String(i + 1)}
        onFocus={noop}
        note={{ tone: "neutral", title: "Imported repair-data.xfdf.", body: "Not in this form: old_phone, fax." }}
        onDismissNote={noop}
      />
    ),
  },
  {
    component: "ExportFormDataDialog",
    state: "open, 19 of 27 fields filled",
    element: () => (
      <ExportFormDataDialog
        open
        baseName="repair-request"
        counts={{ filled: 19, total: 27 }}
        downloads={false}
        onCancel={noop}
        onExport={noop}
      />
    ),
  },
  {
    component: "ResetFormDialog",
    state: "27 fields, 2 locked by a signature",
    element: () => <ResetFormDialog open fields={27} locked={2} onAnswer={noop} />,
  },
  {
    component: "FlattenFormDialog",
    state: "26 fields, a signature field stays",
    element: () => <FlattenFormDialog open fields={26} locked={1} hasSignatureField onAnswer={noop} />,
  },
  {
    component: "FlattenFormDialog",
    state: "a certified file: Flatten anyway",
    element: () => (
      <FlattenFormDialog
        open
        fields={26}
        locked={0}
        hasSignatureField
        certified={{ copyTitle: "Save a copy…" }}
        onCopy={noop}
        onAnswer={noop}
      />
    ),
  },
  {
    component: "FormToolbar",
    state: "two fields need attention",
    element: () => (
      <WithCommands edits={new FakeEdits()} form actions={FORM_ACTIONS}>
        <FormToolbar highlight required={{ filled: 8, total: 9 }} attention={2} />
      </WithCommands>
    ),
  },
  {
    component: "FieldsPanel",
    state: "a field whose entry was refused",
    element: () => (
      <FieldsPanel
        rows={[...FIELD_ROWS.slice(0, 3), { ...FIELD_ROWS[3]!, problem: "Check date" }]}
        current="f4"
        page={0}
        pageName={(i) => String(i + 1)}
        onFocus={noop}
      />
    ),
  },
  {
    component: "ScriptNotice",
    state: "scripts skipped, fields to check",
    element: () => (
      <ScriptNotice
        report={{ handled: 3, skipped: 1, fields: ["Visit reference"], rows: [] }}
        onDetails={noop}
        onDismiss={noop}
      />
    ),
  },
  {
    component: "ScriptDetails",
    state: "open, a skipped script and a handled one",
    element: () => (
      <ScriptDetails
        open
        rows={[
          { where: "Visit reference", what: "Format", state: "skipped" },
          { where: "Total", what: "Calculation", state: "handled" },
        ]}
        onClose={noop}
      />
    ),
  },
  {
    component: "InvalidEntriesDialog",
    state: "saving with one refused answer",
    element: () => (
      <InvalidEntriesDialog question={{ names: ["Earliest visit date"], purpose: "save" }} onAnswer={noop} />
    ),
  },
  {
    component: "SubmitFormDialog",
    state: "an answer the form refused",
    element: () => (
      <SubmitFormDialog
        plan={{ ...SUBMIT, invalid: ["Earliest visit date"] }}
        onSend={noop}
        onCancel={noop}
        onExport={noop}
      />
    ),
  },
  {
    component: "ImportErrorDialog",
    state: "a file that isn’t valid XFDF",
    element: () => (
      <ImportErrorDialog
        error={{ file: "repair-data.xfdf", reason: "This file isn’t valid XFDF (line 14: unclosed field element)." }}
        onClose={noop}
      />
    ),
  },
];

/** Edit mode's handlers for its toolbar's commands, so its buttons are enabled. */
const CONTENT_ACTIONS = Object.fromEntries(
  [
    "tool.select",
    "tool.edit-text",
    "tool.add-text",
    "tool.image",
    "tool.shape",
    "edit.add-watermark",
    "edit.add-header-footer",
    "edit.add-bates",
    "edit.manage-page-marks",
    "edit.history",
  ].map((id) => [id, noop]),
);

/** A page's picture for the page marks preview: ruled lines of "text" and a footer that says "Page 3 of 24". */
function samplePage(): Promise<CanvasImageSource> {
  const canvas = new OffscreenCanvas(560, 724);
  const ctx = canvas.getContext("2d");
  if (ctx !== null) {
    ctx.fillStyle = "#fff";
    ctx.fillRect(0, 0, 560, 724);
    ctx.fillStyle = "#9a958c";
    for (let y = 90; y < 640; y += 22) ctx.fillRect(56, y, y % 66 === 2 ? 300 : 448, 6);
    ctx.fillStyle = "#4a463f";
    ctx.font = "11px Helvetica, Arial, sans-serif";
    ctx.fillText("Page 3 of 24", 462, 677);
  }
  return Promise.resolve(canvas);
}

/** What the page marks dialog needs of the app, apart from what a state chooses. */
export const MARKS_DIALOG: Omit<PageMarksDialogProps, "start"> = {
  isOpen: true,
  onClose: noop,
  labels: Array.from({ length: 24 }, (_, i) => String(i + 1)),
  fileName: "northwind-report.pdf",
  today: new Date(2026, 10, 27),
  fonts: [
    { id: "helvetica", label: "Helvetica" },
    { id: "times", label: "Times" },
    { id: "noto-sans-symbols-2", label: "Noto Sans Symbols 2 · Downloads 660 KB the first time" },
  ],
  lacks: () => [],
  css: () => "Helvetica, Arial, sans-serif",
  canHide: true,
  sizeOf: () => ({ width: 612, height: 792 }),
  picture: samplePage,
  existing: () => Promise.resolve([{ text: "Page 3 of 24", bounds: [492, 734, 576, 748] }]),
  pickImage: () => Promise.resolve(undefined),
  onApply: noop,
};

/** The page marks as Manage page marks lists them. */
const MARKS_LISTED = [
  { id: "m1", kind: "watermark", summary: "DRAFT", pages: "1–24" },
  { id: "m2", kind: "headerFooter", summary: "Northwind · Page [Page] of [Pages]", pages: "2–24" },
  { id: "m3", kind: "bates", summary: "NHT-000001 … NHT-000024", pages: "1–24" },
] as const;

/** A content inspector field showing `value`. */
const shows = <T,>(value: T) => ({ value, onChange: noop });

/** What every content inspector shows. */
const CONTENT_INSPECTED: Pick<ContentInspectorProps, "arrange" | "onDuplicate" | "onDelete" | "opacity" | "context"> = {
  context: "Page 3 · Added by you",
  opacity: shows(100),
  arrange: { onFront: noop, onForward: noop, onBackward: noop, onBack: noop },
  onDuplicate: noop,
  onDelete: noop,
};

/** What an inspector of objects the file already had shows. */
const ORIGINAL_INSPECTED: Pick<ContentInspectorProps, "arrange" | "onDelete" | "context" | "notes"> = {
  context: "Page 3 · Part of the original page",
  arrange: { onFront: noop, onForward: noop, onBackward: noop, onBack: noop },
  onDelete: noop,
  notes: ["Earlier versions stay inside the file until you choose Save as optimised."],
};

/** The position and size of one of them. */
const ORIGINAL_GEOMETRY: NonNullable<ContentInspectorProps["geometry"]> = {
  x: 72,
  y: 120,
  width: 288,
  height: 96,
  rotate: 0,
  keepRatio: true,
  textBox: false,
  fixed: false,
  onChange: noop,
  onKeepRatio: noop,
};

/** The symbols the picker shows. */
const SYMBOLS = [
  { character: "©", name: "copyright" },
  { character: "→", name: "right arrow" },
  { character: "€", name: "euro" },
];

/** What the Paragraph inspector shows of a line of text the file already had. */
const PARAGRAPH: ParagraphInspectorProps = {
  title: "Paragraph",
  context: "Page 3 · Part of the original page",
  excerpt: "Hello, world!",
  fileFont: "Helvetica · 12 pt",
  font: {
    options: [
      { id: "file", label: "Keep the font in the file" },
      { id: "times", label: "Times" },
    ],
    onChange: noop,
    onAddFont: noop,
  },
  size: { value: 12, onChange: noop },
  bold: { value: false, onChange: noop },
  italic: { value: false, onChange: noop },
  onUnderline: noop,
  onAlign: noop,
  onColour: noop,
  editing: false,
  onEdit: noop,
  onDone: noop,
  deleteLabel: "Delete text",
  onDelete: noop,
  notes: ["Changes apply to a whole line of text, not to part of it."],
};

/** Form design (P05): its toolbar, the Fields tab's design view and the inspector. */
const DESIGN_ACTIONS = Object.fromEntries(
  [
    "form-design.select",
    "form-design.add-text-field",
    "form-design.add-check-box",
    "form-design.add-radio-group",
    "form-design.add-dropdown",
    "form-design.add-list-box",
    "form-design.add-button",
    "form-design.add-signature-field",
    "form-design.add-date-field",
    "form-design.toggle-snap",
    "form-design.edit-calculation-order",
    "form-design.toggle-tab-order",
    "form-design.focus-next-unlabelled-field",
    "form-design.close-tool",
    "form-design.open",
  ].map((id) => [id, noop]),
);

const DESIGN_ROWS = [
  { field: "f1", widget: "w1", page: 0, name: "full_name", kind: "text", locked: false },
  { field: "f2", widget: "w2", page: 0, name: "repair_type", kind: "comboBox", locked: false },
  { field: "f3", widget: "w3", page: 0, name: "contact", kind: "radioGroup", locked: false },
  { field: "f4", widget: "w4", page: 1, name: "tenant_signature", kind: "signature", locked: true },
] as const;

const DESIGN_FIELD: DesignFieldView = {
  kind: "text",
  name: "full_name",
  label: "Your full name",
  options: [],
  editable: false,
  multiline: false,
  required: true,
  readOnly: false,
  printed: true,
  geometry: { x: 72, y: 140, width: 218, height: 20 },
  others: ["repair_type", "contact"],
  page: 0,
};

const DESIGN_HANDLERS: Omit<DesignInspectorProps, "count"> = {
  onName: noop,
  onLabel: noop,
  onOptions: noop,
  onEditable: noop,
  onMultiline: noop,
  onRequired: noop,
  onReadOnly: noop,
  onGeometry: noop,
  onLock: noop,
  onPrinted: noop,
  onCaption: noop,
  onSeed: noop,
  onDuplicate: noop,
  onDelete: noop,
};

const design: Example[] = [
  {
    component: "FormDesignToolbar",
    state: "Select on, snapping on, 27 fields",
    element: () => (
      <WithCommands edits={new FakeEdits()} design actions={DESIGN_ACTIONS}>
        <FormDesignToolbar
          tool={undefined}
          snap
          count={27}
          hint="Arrow keys move the field 1 pt · Shift adds 10 · Alt resizes"
        />
      </WithCommands>
    ),
  },
  {
    component: "FormDesignToolbar",
    state: "the dropdown tool in hand, with no field yet",
    element: () => (
      <WithCommands edits={new FakeEdits()} design actions={DESIGN_ACTIONS}>
        <FormDesignToolbar
          tool="dropdown"
          snap={false}
          count={0}
          hint="Drag on the page to draw the field, or click to place it. Escape puts the tool down."
        />
      </WithCommands>
    ),
  },
  {
    component: "FormDesignToolbar",
    state: "Tab order on, two fields without a label",
    element: () => (
      <WithCommands edits={new FakeEdits()} design actions={DESIGN_ACTIONS}>
        <FormDesignToolbar tool={undefined} snap count={12} hint="" tabOrder unlabelled={2} />
      </WithCommands>
    ),
  },
  {
    component: "ContentToolbar",
    state: "Tools menu offering Form design",
    element: () => (
      <WithCommands edits={new FakeEdits()} content design actions={{ ...CONTENT_ACTIONS, ...DESIGN_ACTIONS }}>
        <ContentToolbar tool="select" shape="rect" hint="Click an object you added to select it" />
      </WithCommands>
    ),
  },
  {
    component: "DesignFieldsPanel",
    state: "four fields, one selected and one locked",
    element: () => (
      <DesignFieldsPanel
        rows={DESIGN_ROWS}
        selected={new Set(["f2"])}
        pageName={(i) => String(i + 1)}
        onSelect={noop}
      />
    ),
  },
  {
    component: "DesignFieldsPanel",
    state: "no fields yet",
    element: () => <DesignFieldsPanel rows={[]} selected={new Set()} pageName={(i) => String(i + 1)} onSelect={noop} />,
  },
  {
    component: "DesignInspector",
    state: "a text field",
    element: () => <DesignInspector {...DESIGN_HANDLERS} count={1} field={DESIGN_FIELD} />,
  },
  {
    component: "DesignInspector",
    state: "a name another field has",
    element: () => (
      <DesignInspector
        {...DESIGN_HANDLERS}
        count={1}
        field={DESIGN_FIELD}
        nameError="Another field is called repair_type"
      />
    ),
  },
  {
    component: "DesignInspector",
    state: "a dropdown with three options",
    element: () => (
      <DesignInspector
        {...DESIGN_HANDLERS}
        count={1}
        field={{
          ...DESIGN_FIELD,
          kind: "comboBox",
          name: "repair_type",
          options: [
            { export: "Plumbing" },
            { export: "Heating", display: "Heating and hot water" },
            { export: "Other" },
          ],
        }}
      />
    ),
  },
  {
    component: "DesignInspector",
    state: "a signature field that locks the fields it names",
    element: () => (
      <DesignInspector
        {...DESIGN_HANDLERS}
        count={1}
        field={{
          ...DESIGN_FIELD,
          kind: "signature",
          name: "tenant_signature",
          lock: { action: "include", fields: ["contact"] },
          seed: { reasons: ["I agree to the repair", "I am the tenant"], reasonsRequired: true },
        }}
      />
    ),
  },
  {
    component: "DesignInspector",
    state: "a push button, hidden when printed",
    element: () => (
      <DesignInspector
        {...DESIGN_HANDLERS}
        count={1}
        field={{ ...DESIGN_FIELD, kind: "pushButton", name: "send", caption: "Send the form", printed: false }}
      />
    ),
  },
  {
    component: "DesignInspector",
    state: "a PDF/A file, which prints every field",
    element: () => (
      <DesignInspector
        {...DESIGN_HANDLERS}
        count={1}
        field={DESIGN_FIELD}
        printDisabled="This file is PDF/A, which prints every field."
      />
    ),
  },
  {
    component: "DesignInspector",
    state: "a field a signature locks",
    element: () => (
      <DesignInspector
        {...DESIGN_HANDLERS}
        count={1}
        field={{ ...DESIGN_FIELD, locked: "Locked by the signature in “Sig1”. Changing it asks first." }}
      />
    ),
  },
  {
    component: "DesignInspector",
    state: "a total: a currency format and the sum of two fields",
    element: () => (
      <DesignInspector
        {...DESIGN_HANDLERS}
        count={1}
        field={{ ...DESIGN_FIELD, name: "total", label: "Total to pay", others: ["rent", "deposit", "contact"] }}
        behaviour={{
          format: {
            type: "number",
            decimals: 2,
            separator: "commaDot",
            negative: "parentheses",
            currency: "£",
            prepend: true,
          },
          validate: { min: 0 },
          calculate: { function: "sum", fields: ["rent", "deposit"] },
        }}
        onCalculationOrder={() => undefined}
      />
    ),
  },
  {
    component: "DesignInspector",
    state: "a text field on a PDF/A file",
    element: () => (
      <DesignInspector
        {...DESIGN_HANDLERS}
        count={1}
        field={DESIGN_FIELD}
        behaviour={{ format: { type: "date", pattern: "dd/mm/yyyy" } }}
        behaviourDisabled="This file is PDF/A, which doesn't allow formats, validation or calculations."
      />
    ),
  },
  {
    component: "DesignTabOrderPanel",
    state: "a custom order, the second stop selected and one without a label",
    element: () => (
      <DesignTabOrderPanel
        page={0}
        pageName="1"
        order="custom"
        stops={[
          { widget: "w1", field: "f1.0", name: "full_name", label: "Your full name" },
          { widget: "w2", field: "f2.0", name: "key_entry", label: "" },
          { widget: "w3", field: "f3.0", name: "repair_type", label: "Kind of repair" },
        ]}
        selected="w2"
        onOrder={noop}
        onMove={noop}
        onSelect={noop}
      />
    ),
  },
  {
    component: "DesignTabOrderPanel",
    state: "rows on an untagged file, where Document structure can't be chosen",
    element: () => (
      <DesignTabOrderPanel
        page={0}
        pageName="1"
        order="rows"
        stops={[{ widget: "w1", field: "f1.0", name: "full_name", label: "Your full name" }]}
        structureOff="Document structure needs a tagged file, and this one isn't tagged."
        onOrder={noop}
        onMove={noop}
        onSelect={noop}
      />
    ),
  },
  {
    component: "DesignLabelTools",
    state: "a check box without a label, with text nearby, on a tagged file",
    element: () => (
      <DesignLabelTools
        label=""
        spoken="check box, not checked"
        nearby="You may enter with a key if I'm not at home"
        stop={2}
        stops={12}
        tagged
        tagNew
        unlabelled={1}
        onLabel={noop}
        onStop={noop}
        onTagNew={noop}
        onNextUnlabelled={noop}
      />
    ),
  },
  {
    component: "DesignLabelTools",
    state: "a labelled text field on an untagged file",
    element: () => (
      <DesignLabelTools
        label="Your full name"
        spoken="text field, blank"
        stop={1}
        stops={12}
        tagged={false}
        tagNew
        unlabelled={0}
        onLabel={noop}
        onStop={noop}
        onTagNew={noop}
        onNextUnlabelled={noop}
      />
    ),
  },
  {
    component: "CalculationOrderDialog",
    state: "three totals in the order they run",
    element: () => (
      <CalculationOrderDialog
        fields={[
          { id: "f1.0", name: "subtotal" },
          { id: "f2.0", name: "tax" },
          { id: "f3.0", name: "total" },
        ]}
        onOrder={noop}
        onClose={noop}
      />
    ),
  },
  {
    component: "DesignInspector",
    state: "three fields selected",
    element: () => <DesignInspector {...DESIGN_HANDLERS} count={3} shared={{ required: true, readOnly: false }} />,
  },
  {
    component: "SuggestionsPanel",
    state: "five suggestions, one accepted and one rejected, with a grouping hint",
    element: () => (
      <SuggestionsPanel
        rows={SUGGESTION_ROWS}
        running={undefined}
        current="0-1"
        chosen={new Set(["0-1"])}
        hints={[{ ids: ["0-3", "0-4"], titles: ["Contact: Phone", "Contact: Letter"] }]}
        pageName={(i) => String(i + 1)}
        onSelect={noop}
        onAccept={noop}
        onReject={noop}
        onRestore={noop}
        onGroup={noop}
      />
    ),
  },
  {
    component: "SuggestionsPanel",
    state: "looking for fields",
    element: () => (
      <SuggestionsPanel
        rows={[]}
        running={2}
        current={undefined}
        chosen={new Set()}
        hints={[]}
        pageName={(i) => String(i + 1)}
        onSelect={noop}
        onAccept={noop}
        onReject={noop}
        onRestore={noop}
        onGroup={noop}
      />
    ),
  },
  {
    component: "SuggestionInspector",
    state: "a suggested date field",
    element: () => (
      <SuggestionInspector
        suggestion={{
          ...(SUGGESTION_ROWS[1] as SuggestionRow),
          index: 2,
          count: 5,
          reason: "A ruled line beside the label ‘Date first noticed’. The label asks for a date.",
          name: "date_first_noticed",
          tooltip: "Date first noticed",
          pattern: "mm/dd/yyyy",
        }}
        nameError={undefined}
        onKind={noop}
        onName={noop}
        onLabel={noop}
        onPattern={noop}
        onAccept={noop}
        onReject={noop}
        onNext={noop}
      />
    ),
  },
  {
    component: "SuggestionsLeaveDialog",
    state: "seven suggestions not reviewed",
    element: () => <SuggestionsLeaveDialog pending={7} onAnswer={noop} />,
  },
];

/** The rows of the suggestions examples: a flat repair request form's page 1. */
const SUGGESTION_ROWS: readonly SuggestionRow[] = [
  { id: "0-0", page: 0, title: "Your full name", kind: "text", boxes: 1, multiline: false, status: "accepted" },
  { id: "0-1", page: 0, title: "Date first noticed", kind: "date", boxes: 1, multiline: false, status: "pending" },
  { id: "0-2", page: 0, title: "Describe the problem", kind: "text", boxes: 1, multiline: true, status: "rejected" },
  { id: "0-3", page: 0, title: "Contact: Phone", kind: "check", boxes: 1, multiline: false, status: "pending" },
  { id: "0-4", page: 0, title: "Contact: Letter", kind: "check", boxes: 1, multiline: false, status: "pending" },
];

/** Edit mode (A01, A02): its toolbar, the inspectors of its three kinds, the symbol picker and the refused file. */
const content: Example[] = [
  {
    component: "ContentToolbar",
    state: "Add text on, with its hint",
    element: () => (
      <WithCommands edits={new FakeEdits()} content actions={CONTENT_ACTIONS}>
        <ContentToolbar
          tool="text"
          shape="rect"
          hint="Click to place a text box, or drag to set its width · Esc to finish"
          summary={{ text: "2 edits on page 9", reviewable: true }}
        />
      </WithCommands>
    ),
  },
  {
    component: "ContentToolbar",
    state: "Edit text on, with its hint",
    element: () => (
      <WithCommands edits={new FakeEdits()} content actions={CONTENT_ACTIONS}>
        <ContentToolbar
          tool="edit-text"
          shape="rect"
          hint="Click a line of text to edit it · Dashed outlines show editable text · Enter finishes, Esc cancels"
          summary={{ text: "No edits yet", reviewable: false }}
        />
      </WithCommands>
    ),
  },
  {
    component: "ContentToolbar",
    state: "Select on, no handlers yet",
    element: () => (
      <WithCommands edits={new FakeEdits()} content>
        <ContentToolbar tool="select" shape="ellipse" hint="Click an object you added to select it" />
      </WithCommands>
    ),
  },
  {
    component: "ContentInspector",
    state: "an image, with its file line and alternative text",
    element: () => (
      <ContentInspector
        {...CONTENT_INSPECTED}
        title="Image"
        geometry={{
          x: 72,
          y: 40,
          width: 144,
          height: 44,
          rotate: 0,
          keepRatio: true,
          textBox: false,
          fixed: false,
          onChange: noop,
          onKeepRatio: noop,
        }}
        image={{
          file: "northwind-logo.png · 640 × 196 px · PNG",
          onReplace: noop,
          crop: { left: 0, top: 0, right: 12, bottom: 0, onChange: noop },
        }}
        alt={{ text: "Northwind logo", decorative: false, onText: noop, onDecorative: noop }}
        deleteLabel="Delete image"
      />
    ),
  },
  {
    component: "ContentInspector",
    state: "a picture the file already had, with alternative text its PDF/UA claim needs",
    element: () => (
      <ContentInspector
        {...ORIGINAL_INSPECTED}
        title="Image"
        geometry={ORIGINAL_GEOMETRY}
        image={{ onReplace: noop, crop: { left: 0, top: 0, right: 0, bottom: 0, onChange: noop } }}
        alt={{
          text: "",
          decorative: false,
          help: "Read aloud by screen readers in place of the picture.",
          error: "Needed to keep the PDF/UA claim.",
          onText: noop,
        }}
        deleteLabel="Delete image"
      />
    ),
  },
  {
    component: "ContentInspector",
    state: "four shapes the file already had, as a group",
    element: () => (
      <ContentInspector
        {...ORIGINAL_INSPECTED}
        title="4 shapes"
        geometry={ORIGINAL_GEOMETRY}
        deleteLabel="Delete shapes"
      />
    ),
  },
  {
    component: "ContentInspector",
    state: "a text block the file already had",
    element: () => (
      <ContentInspector
        {...ORIGINAL_INSPECTED}
        title="Text block"
        geometry={ORIGINAL_GEOMETRY}
        deleteLabel="Delete text block"
        onEditText={noop}
      />
    ),
  },
  {
    component: "ParagraphInspector",
    state: "a line of the file's own text, in its own font",
    element: () => <ParagraphInspector {...PARAGRAPH} />,
  },
  {
    component: "ParagraphInspector",
    state: "typing, with a character the file's font lacks drawn in another font",
    element: () => (
      <ParagraphInspector
        {...PARAGRAPH}
        editing
        onRevert={noop}
        notice={{
          tone: "warning",
          title: "1 character uses another font.",
          body: "The font in this file has no “č”. lamina draws it in Times-Roman and keeps the rest in the file’s font.",
        }}
      />
    ),
  },
  {
    component: "ParagraphInspector",
    state: "a subset of an open-source font, offered whole",
    element: () => (
      <ParagraphInspector
        {...PARAGRAPH}
        openFont={{ kind: "found", family: "Inter", licence: "SIL Open Font License", onGet: noop }}
      />
    ),
  },
  {
    component: "ParagraphInspector",
    state: "getting an open-source font, three of seven files in",
    element: () => (
      <ParagraphInspector
        {...PARAGRAPH}
        openFont={{ kind: "getting", family: "Inter", done: 3, total: 7, onCancel: noop }}
      />
    ),
  },
  {
    component: "ParagraphInspector",
    state: "an open-source font got whole: any letter it has can be typed",
    element: () => (
      <ParagraphInspector
        {...PARAGRAPH}
        font={{ ...PARAGRAPH.font, options: [{ id: "file", label: "Inter · the whole font" }] }}
        openFont={{ kind: "ready", family: "Inter", onDone: noop }}
      />
    ),
  },
  {
    component: "ParagraphInspector",
    state: "an open-source font that couldn't be got, offline",
    element: () => <ParagraphInspector {...PARAGRAPH} openFont={{ kind: "failed", family: "Inter", onGet: noop }} />,
  },
  {
    component: "ParagraphInspector",
    state: "a font that isn't open source: add its file or use one that looks close",
    element: () => (
      <ParagraphInspector
        {...PARAGRAPH}
        editing
        openFont={{
          kind: "closed",
          family: "HelveticaNeue Light",
          onAddFont: noop,
          near: { family: "Lamina Sans", onUse: noop },
        }}
      />
    ),
  },
  {
    component: "ParagraphInspector",
    state: "text that can't be edited in place, with the engine's reason",
    element: () => (
      <ParagraphInspector
        {...PARAGRAPH}
        refusal={{
          title: "This text can’t be edited in place.",
          body: "Its letters are drawn as shapes with no record of which characters they are, so lamina can’t retype them in the same font.",
          detail: "Details: type3-font",
          onSelect: noop,
        }}
      />
    ),
  },
  {
    component: "ContentInspector",
    state: "an object Lamina PDF can't change safely, with its reason",
    element: () => (
      <ContentInspector
        {...ORIGINAL_INSPECTED}
        title="Shape"
        geometry={ORIGINAL_GEOMETRY}
        locked="Lamina PDF can’t change this object safely (it clips what is drawn after it)."
        deleteLabel="Delete shape"
      />
    ),
  },
  {
    component: "ContentInspector",
    state: "a rectangle, outlined and unfilled",
    element: () => (
      <ContentInspector
        {...CONTENT_INSPECTED}
        title="Rectangle"
        geometry={{
          x: 120,
          y: 300,
          width: 200,
          height: 60,
          rotate: 15,
          keepRatio: false,
          textBox: false,
          fixed: false,
          onChange: noop,
          onKeepRatio: noop,
        }}
        shape={{
          fill: choice("none"),
          stroke: choice("teal"),
          dash: { value: "dashed", onChange: noop },
          width: { value: 1.5, onChange: noop },
        }}
        deleteLabel="Delete shape"
      />
    ),
  },
  {
    component: "ContentInspector",
    state: "a text box in a bundled font that lacks a character",
    element: () => (
      <ContentInspector
        {...CONTENT_INSPECTED}
        title="Text box"
        geometry={{
          x: 72,
          y: 100,
          width: 240,
          height: 48,
          rotate: 0,
          keepRatio: false,
          textBox: true,
          fixed: false,
          onChange: noop,
          onKeepRatio: noop,
        }}
        text={{
          font: {
            value: "newsreader",
            onChange: noop,
            options: [
              { id: "helvetica", label: "Helvetica" },
              { id: "newsreader", label: "Newsreader" },
              { id: "symbols", label: "Noto Sans Symbols 2", note: "downloads 660 KB the first time" },
              { id: "locked", label: "Restricted Sans", note: "its licence doesn’t allow saving it", disabled: true },
            ],
          },
          size: shows(12),
          bold: shows(false),
          italic: shows(true),
          align: shows<"left" | "center" | "right">("left"),
          colour: shows<"ink" | undefined>("ink"),
          fontNote: "“→” isn’t in this font; lamina draws it in Noto Sans Symbols 2.",
          onInsertSymbol: noop,
          onAddFont: noop,
        }}
        deleteLabel="Delete text box"
      />
    ),
  },
  {
    component: "SymbolPicker",
    state: "open, with the cost of the symbol font",
    element: () => (
      <SymbolPicker
        open
        sections={[{ id: "punctuation", label: "Punctuation", symbols: SYMBOLS }]}
        find={() => []}
        onPick={noop}
        onClose={noop}
        cost="Noto Sans Symbols 2 downloads 660 KB the first time a symbol needs it."
      />
    ),
  },
  {
    component: "AltTextDialog",
    state: "asking for a picture on a PDF/UA file",
    element: () => <AltTextDialog file="IMG_2041" onAnswer={noop} />,
  },
  {
    component: "UnsupportedImageDialog",
    state: "a HEIC file refused",
    element: () => <UnsupportedImageDialog file="holiday.heic" onClose={noop} />,
  },
  {
    component: "PageMarksDialog",
    state: "Watermark tab, no text yet",
    element: () => <PageMarksDialog {...MARKS_DIALOG} start={{ mode: "add", tab: "watermark" }} />,
  },
  {
    component: "PageMarksDialog",
    state: "Header & footer tab, a page number over the one the page shows",
    element: () => <PageMarksDialog {...MARKS_DIALOG} start={{ mode: "add", tab: "headerFooter" }} />,
  },
  {
    component: "PageMarksDialog",
    state: "Bates numbers tab",
    element: () => <PageMarksDialog {...MARKS_DIALOG} start={{ mode: "add", tab: "bates" }} />,
  },
  {
    component: "PageMarksDialog",
    state: "editing a watermark, with Remove",
    element: () => (
      <PageMarksDialog
        {...MARKS_DIALOG}
        onRemove={noop}
        start={{
          mode: "edit",
          edit: {
            tab: "watermark",
            pages: Array.from({ length: 24 }, (_, i) => i),
            values: {
              source: "text",
              text: "DRAFT",
              fontId: "helvetica",
              size: 96,
              colour: "red",
              opacity: 30,
              angle: 45,
              layer: "front",
              hideable: true,
            },
          },
        }}
      />
    ),
  },
  {
    component: "PageMarksDialog",
    state: "a PDF/A-1 file leaves out Readers can hide it",
    element: () => <PageMarksDialog {...MARKS_DIALOG} canHide={false} start={{ mode: "add", tab: "watermark" }} />,
  },
  {
    component: "PageMarksDialog",
    state: "adding to many pages, with progress",
    element: () => (
      <PageMarksDialog {...MARKS_DIALOG} working={{ value: 62 }} start={{ mode: "add", tab: "headerFooter" }} />
    ),
  },
  {
    component: "PageMarksDialog",
    state: "a certified file, which saving would invalidate",
    element: () => (
      <PageMarksDialog
        {...MARKS_DIALOG}
        signed={[{ restriction: "docMdp", permission: 1 }]}
        start={{ mode: "add", tab: "bates" }}
      />
    ),
  },
  {
    component: "ManagePageMarksDialog",
    state: "three marks",
    element: () => <ManagePageMarksDialog isOpen marks={MARKS_LISTED} onEdit={noop} onRemove={noop} onClose={noop} />,
  },
  {
    component: "ManagePageMarksDialog",
    state: "no marks yet",
    element: () => <ManagePageMarksDialog isOpen marks={[]} onEdit={noop} onRemove={noop} onClose={noop} />,
  },
];

export const EXAMPLES: readonly Example[] = [
  ...topBar,
  ...findBar,
  ...findResults,
  ...history,
  ...threads,
  ...attachments,
  ...bookmarks,
  ...links,
  ...organise,
  ...comment,
  ...forms,
  ...design,
  ...content,
  ...saveStrip,
  ...claims,
  ...buttons,
  ...documentTabs,
  ...toggles,
  ...rail,
  ...status,
  ...fields,
  ...choices,
  ...pickers,
  ...feedback,
  ...repairs,
  ...readerMode,
  ...inspectorExamples,
  ...sanitiseExamples,
  ...protectExamples,
  ...redactExamples,
];
