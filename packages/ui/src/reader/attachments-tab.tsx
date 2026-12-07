// The Attachments tab's panel (O14), the same for both readers: the files the engine read (and reads
// again after every edit), the selected one's details and checksum, saving one out after O14's
// warning for a program, and, in Organise, changing a file's description and relationship and
// deleting it, each one step of the edit session, with a toast offering Undo after a deletion.
// What differs between the readers is where the bytes go: the web saves a download (or a save-dialog
// file) and reads files it is given, the desktop's engine process writes and reads the files itself.
// Each reader hands this panel that part as `io`. Attachments never leave the device.

import { type ReactNode, useEffect, useState } from "react";
import type { EditSlice } from "../edit/edit-controls.js";
import { blockedReason, forbiddenReason } from "../edit/outcome.js";
import { laterMessage } from "../later-messages.js";
import { message } from "../messages.js";
import type { ToastQueue } from "../overlays/toast-region.js";
import type { ShellLayout } from "../shell/layout.js";
import { RAIL_DRAWER_QUERY } from "../shell/left-rail.js";
import type { ModeRegistry } from "../shell/modes.js";
import { type ExternalStore, useMediaQuery, useStoreState } from "../state/hooks.js";
import { type AttachmentData, attachmentName, isProgram } from "./attachments.js";
import {
  type AttachmentChange,
  AttachmentsPanel,
  type ChecksumState,
  ProgramWarningDialog,
} from "./attachments-panel.js";
import { formatBytes } from "./bytes.js";
import { pageLabel } from "./outline-model.js";
import { pdfDateInstant } from "./properties-form.js";

/**
 * A portfolio, as `@laminapdf/sdk`'s `collection()` gives it, so far as the tab shows it: its
 * schema's columns, and each file's values. This package depends on neither the SDK nor the viewer.
 */
export interface PortfolioData {
  readonly schema: readonly {
    readonly key: string;
    readonly name?: string | undefined;
    readonly kind: string;
    readonly visible: boolean;
  }[];
  readonly files: readonly {
    readonly attachment?: string | undefined;
    readonly values?: Readonly<Record<string, unknown>> | undefined;
  }[];
}

/** What the tab reads of the reader's state. */
export interface AttachmentsTabState {
  readonly attachments: readonly AttachmentData[];
  /** The largest file the document can read back out; undefined while unknown. */
  readonly attachmentLimit: number | undefined;
  /** The portfolio the document is, read with the attachments; undefined for one that isn't. */
  readonly collection: PortfolioData | undefined;
  /** The pages, for the label of the page an attachment belongs to. */
  readonly pages: readonly { readonly label?: string }[];
  /** The view, to go to the page an attachment belongs to. */
  readonly viewer:
    | {
        /** Goes to page `index` (0-based). */
        goToPage(index: number): void;
        /** The edit session, for whether the file's limits let Organise change its files. */
        readonly edits?: ExternalStore<Pick<EditSlice, "blocked" | "forbidden">>;
      }
    | undefined;
}

/** What the tab asks of the reader's engine. */
export interface AttachmentsEngine extends ExternalStore<AttachmentsTabState> {
  /** Applies `ops` as one step of the edit session, named `label`. */
  applyEdits(ops: object[], label: string): Promise<void>;
  /** The verdict on the embedded file `id`'s checksum, read with its bytes. */
  checksumOf(id: string): Promise<ChecksumState>;
  /** Undoes the last step of the edit session. */
  undo(): void;
}

/** What each reader does with the bytes of the files it saves out and takes in. */
export interface AttachmentsIo {
  /** Saves `file` out, exactly as attached. */
  readonly save: (file: AttachmentData) => Promise<void>;
  /** What the save button says; "Download" where a save is a download. */
  readonly saveLabel?: string | undefined;
  /** Add file…: asks for files and attaches them. Absent where Organise can't. */
  readonly add?: (() => Promise<void>) | undefined;
  /** Files dropped on the panel are attached. Absent where a drop gives no file. */
  readonly drop?: ((files: readonly File[]) => Promise<void>) | undefined;
}

/** Props of `AttachmentsTab`. */
export interface AttachmentsTabProps {
  readonly engine: AttachmentsEngine;
  readonly io: AttachmentsIo;
  readonly layout: ShellLayout;
  readonly toasts: ToastQueue;
  readonly modes: ModeRegistry;
  /** Organise mode is on. */
  readonly organising: boolean;
  /** Save an optimised copy…, which drops what earlier versions still hold. */
  readonly saveOptimised?: (() => void) | undefined;
}

/** Whether `file` is larger than the document can read back out (its `maxStreamDecoded` limit). */
export function fileTooLarge(file: { readonly size?: number }, limit: number | undefined): boolean {
  return limit !== undefined && (file.size ?? 0) > limit;
}

/** The selected file's checksum verdict, read with its bytes when it is selected. */
function useChecksum(
  engine: AttachmentsEngine,
  file: AttachmentData | undefined,
  limit: number | undefined,
): ChecksumState | undefined {
  const [checksum, setChecksum] = useState<{ id: string; state: ChecksumState } | undefined>(undefined);
  const id = file?.id;
  const readable = file?.embedded === true && file.hasChecksum && !fileTooLarge(file, limit);
  useEffect(() => {
    if (id === undefined || !readable) return;
    let live = true;
    setChecksum({ id, state: "checking" });
    engine.checksumOf(id).then(
      (state) => {
        if (live) setChecksum({ id, state });
      },
      () => {
        if (live) setChecksum(undefined);
      },
    );
    return () => {
      live = false;
    };
  }, [engine, id, readable]);
  if (file === undefined) return undefined;
  if (!file.hasChecksum) return "absent";
  return checksum?.id === file.id ? checksum.state : undefined;
}

/** An edit session with nothing blocked or forbidden, for a view that has none. */
const NO_EDITS: ExternalStore<Pick<EditSlice, "blocked" | "forbidden">> = {
  getState: () => ({ blocked: undefined }),
  subscribe: () => () => undefined,
};

/**
 * Why Organise can't change the files: the edit session is blocked, or the file's limits forbid
 * changing its content (bit 4), which adding, describing and deleting a file need.
 */
function useLocked(edits: ExternalStore<Pick<EditSlice, "blocked" | "forbidden">> | undefined) {
  return useStoreState(edits ?? NO_EDITS, (s) => blockedReason(s.blocked) ?? forbiddenReason(s.forbidden, "edit"));
}

/** The kinds of portfolio column a row shows under its name: those the row doesn't show already. */
const COLUMN_KINDS = new Set(["text", "date", "number", "created"]);

/**
 * A portfolio's visible columns for each file, as "Owner: Finance" lines (O14), in the schema's
 * order; none for a document that isn't a portfolio.
 */
function columnLines(collection: PortfolioData | undefined): ((id: string) => readonly string[]) | undefined {
  if (collection === undefined) return undefined;
  const fields = collection.schema.filter((f) => f.visible && COLUMN_KINDS.has(f.kind));
  return (id) => {
    const values = collection.files.find((f) => f.attachment === id)?.values ?? {};
    return fields.flatMap((f) => {
      const value = values[f.key];
      if (value === undefined) return [];
      const at = f.kind === "date" && typeof value === "string" ? pdfDateInstant(value) : undefined;
      const shown = at === undefined ? String(value) : at.toLocaleDateString(undefined, { dateStyle: "medium" });
      return [`${f.name ?? f.key}: ${shown}`];
    });
  };
}

/** Changes `file` as an Organise field asked, as one step named by the file. */
function change(engine: AttachmentsEngine, file: AttachmentData, patch: AttachmentChange): void {
  const op = { op: "updateAttachment", args: { attachment: file.id, ...patch } };
  void engine
    .applyEdits([op], laterMessage("attachments.label.update", { name: attachmentName(file) }))
    .catch(reportError);
}

/** Deletes `file` as one step named by it, then says so with Undo (O14). */
async function remove(engine: AttachmentsEngine, toasts: ToastQueue, file: AttachmentData): Promise<void> {
  const op = { op: "deleteAttachment", args: { attachment: file.id } };
  await engine.applyEdits([op], laterMessage("attachments.label.delete", { name: attachmentName(file) }));
  toasts.add({
    message: laterMessage("attachments.deleted"),
    action: { label: message("command.edit.undo"), onPress: () => engine.undo() },
  });
}

/** The files the open document carries, and what can be done with them. */
export function AttachmentsTab(props: AttachmentsTabProps): ReactNode {
  const { engine, io, layout, toasts, modes, organising } = props;
  const covers = useMediaQuery(RAIL_DRAWER_QUERY);
  const files = useStoreState(engine, (s) => s.attachments);
  const limit = useStoreState(engine, (s) => s.attachmentLimit);
  const collection = useStoreState(engine, (s) => s.collection);
  const pages = useStoreState(engine, (s) => s.pages);
  const viewer = useStoreState(engine, (s) => s.viewer);
  const locked = useLocked(viewer?.edits);
  const [selected, setSelected] = useState<string | undefined>(undefined);
  const [program, setProgram] = useState<AttachmentData | undefined>(undefined);
  const [deleted, setDeleted] = useState(false);
  const shown = files.find((f) => f.id === selected) ?? files[0];
  const checksum = useChecksum(engine, shown, limit);
  const save = (file: AttachmentData) => {
    // A program is never opened; saving one waits for O14's warning.
    if (isProgram(file)) setProgram(file);
    else void io.save(file).catch(reportError);
  };
  const { add, drop } = io;
  const editing = organising
    ? {
        onAdd: add === undefined ? undefined : () => void add().catch(reportError),
        onDrop: drop === undefined ? undefined : (dropped: readonly File[]) => void drop(dropped).catch(reportError),
        onChange: (file: AttachmentData, patch: AttachmentChange) => change(engine, file, patch),
        onDelete: (file: AttachmentData) =>
          void remove(engine, toasts, file)
            .then(() => setDeleted(true))
            .catch(reportError),
      }
    : { onEditInOrganise: () => modes.switchTo("organise") };
  return (
    <>
      <AttachmentsPanel
        files={files}
        organise={organising}
        locked={organising ? locked : undefined}
        selected={shown?.id}
        onSelect={setSelected}
        pageName={(index) => pageLabel(pages, index)}
        checksum={checksum}
        tooLarge={shown !== undefined && fileTooLarge(shown, limit) ? formatBytes(limit ?? 0) : undefined}
        saveLabel={io.saveLabel ?? laterMessage("attachments.download")}
        columns={columnLines(collection)}
        onSave={save}
        {...editing}
        onGoToPage={(index) => {
          viewer?.goToPage(index);
          if (covers) layout.setRailOpen(false);
        }}
        history={deleted && props.saveOptimised !== undefined ? { onSaveOptimised: props.saveOptimised } : undefined}
      />
      <ProgramWarningDialog
        name={program === undefined ? undefined : attachmentName(program)}
        onAnswer={(yes) => {
          const file = program;
          setProgram(undefined);
          if (yes && file !== undefined) void io.save(file).catch(reportError);
        }}
      />
    </>
  );
}
