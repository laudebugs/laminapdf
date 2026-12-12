// The home screen's way in (R01): a heading, the drop zone that explains the window takes a
// dropped or pasted PDF, and Choose a file. While files are dragged over the window, an overlay
// says a drop will open them. A file that isn't a PDF, by its name or its header, is refused with a
// message, and the reader stays on the home screen. A link pasted on its own makes the zone ask
// once before the site is contacted; a pasted file needs no ask, as opening it sends no request.
// The recent list and the privacy line come from the shell, under it.

import { Icon } from "@laminapdf/icons/react";
import {
  type ReactNode,
  type RefObject,
  useEffect,
  useEffectEvent,
  useId,
  useLayoutEffect,
  useRef,
  useState,
} from "react";
import { Button } from "../components/button.js";
import { type KeyPlatform, ShortcutChip } from "../components/shortcut-chip.js";
import { message } from "../messages.js";
import { usePlatform } from "../platform/context.js";
import type { PlatformFile } from "../platform/types.js";
import type { ReaderController } from "../state/reader-controller.js";
import { fileNameIn, linkIn, secured, type WebLink } from "./web-link.js";

/** Props of `OpenDropZone`. */
export interface OpenDropZoneProps {
  /** The reader that opens what is chosen, dropped or pasted. */
  reader: ReaderController;
  /** How the paste shortcut is written. */
  keys: KeyPlatform;
  /** What follows the zone on the home screen: recent files, the privacy line. */
  children?: ReactNode;
  /**
   * Moves focus to the heading as the zone shows (R19): the shell asks for it after a close, so
   * focus doesn't vanish with the control that closed the document.
   */
  focusHeading?: boolean;
  /**
   * A document chosen here is opening: the screen stays until it is open, so the two can switch
   * views, but takes no more clicks or keys.
   */
  busy?: boolean;
  /**
   * Opens the web address a person confirmed. Pass it only when the shell can open addresses
   * (`canOpenUrl`): a link pasted on this screen is then asked about first, and handed here on Open.
   */
  onOpenLink?: (url: string) => void;
}

const PASTE = { mac: "Mod+V", other: "Mod+V" };
const ENTER = { mac: "Enter", other: "Enter" };
const ESCAPE = { mac: "Esc", other: "Esc" };

/** The home screen's drop zone and Choose a file; the whole window takes drops and pastes while it shows. */
export function OpenDropZone({
  reader,
  keys,
  children,
  focusHeading = false,
  busy = false,
  onOpenLink,
}: OpenDropZoneProps): ReactNode {
  const platform = usePlatform();
  const heading = useId();
  const headingRef = useRef<HTMLHeadingElement>(null);
  useEffect(() => {
    if (focusHeading) headingRef.current?.focus();
  }, [focusHeading]);
  const [dragging, setDragging] = useState(false);
  const [problem, setProblem] = useState("");
  const link = usePendingLink(headingRef, onOpenLink);
  // Each choice, drop or paste supersedes the last; a slow check of an earlier one opens nothing.
  const latest = useRef(0);
  const accept = async (files: PlatformFile[]) => {
    const [file] = files;
    if (file === undefined) return;
    latest.current += 1;
    const turn = latest.current;
    link.clear();
    const refused = await refusal(file);
    if (turn !== latest.current || reader.getState().phase !== "empty") return;
    setProblem(refused ?? "");
    if (refused === undefined) await reader.open(file);
  };
  // Only getting the files can fail here: the reader reports its own failures (an open never rejects).
  const take = (files: Promise<PlatformFile[]>) =>
    void files.then(accept, () => setProblem(message("reader.open.unreadable")));
  // The platform reads the transfer before anything awaits, while its items are still there.
  const onFiles = useEffectEvent((data: DataTransfer) => take(platform.filesFromDataTransfer(data)));
  const canTakeLinks = onOpenLink !== undefined && platform.capabilities.canOpenUrl;
  // A link pasted while a document opens (the zone is inert) has nothing to answer it.
  const onPasteLink = useEffectEvent((pasted: WebLink) => {
    if (busy) return;
    latest.current += 1;
    setProblem("");
    link.ask(pasted);
  });
  // A shell that takes drops itself (the desktop's main process) leaves the zone only pastes.
  useIntake(window, !platform.capabilities.shellTakesDrops, canTakeLinks, { setDragging, onFiles, onPasteLink });
  return (
    // The scroll area fills the reader's canvas, which clips its overflow for the page viewer, so
    // a long Recent list scrolls with the window's scrollbar at the canvas's edge.
    <div className="paper-open-scroll" inert={busy} aria-busy={busy || undefined}>
      <section className="paper-open" aria-labelledby={heading}>
        <h1 id={heading} ref={headingRef} tabIndex={-1} className="paper-open-heading">
          {message("reader.open.heading")}
        </h1>
        <div className="paper-open-zone">
          {link.pending === undefined ? (
            // The picker's files take the same check as a drop's, so a file is never treated two ways.
            <IdleZone
              links={canTakeLinks}
              keys={keys}
              problem={problem}
              onChoose={() => take(platform.openFiles({ multiple: false }))}
            />
          ) : (
            <PastedLink
              link={link.pending}
              keys={keys}
              onOpen={(url) => {
                latest.current += 1;
                link.open(url);
              }}
              onSecure={link.secure}
              onCancel={link.cancel}
            />
          )}
        </div>
        {children}
        {dragging ? <DropOverlay>{message("reader.open.dropping")}</DropOverlay> : null}
      </section>
    </div>
  );
}

/**
 * Listens on `target` for what the zone takes: drops (unless `drops` is false), pasted files and,
 * when `canTakeLinks`, pasted links. It runs before the home screen paints: once the screen says the
 * window takes a drop or a paste, it does. A listener added after the paint (useEffect) left a
 * moment, long on a slow start, when a drop went to the browser, which opened the file in place of the app.
 */
function useIntake(
  target: Window,
  drops: boolean,
  canTakeLinks: boolean,
  on: {
    setDragging: (dragging: boolean) => void;
    onFiles: (data: DataTransfer) => void;
    onPasteLink: (link: WebLink) => void;
  },
): void {
  // The latest handlers, so the listeners stay on while the handlers change.
  const dragging = useEffectEvent(on.setDragging);
  const files = useEffectEvent(on.onFiles);
  const pasted = useEffectEvent(on.onPasteLink);
  useLayoutEffect(
    () =>
      listenForFiles(target, {
        drops,
        onDragging: dragging,
        onFiles: files,
        onLink: canTakeLinks ? pasted : undefined,
      }),
    [target, drops, canTakeLinks],
  );
}

/**
 * The link a paste left waiting for a yes or no, and the way to say no: Cancel, or Escape wherever
 * the focus is. Saying no puts the focus on the heading, as the control that held it is gone.
 */
function usePendingLink(heading: RefObject<HTMLElement | null>, onOpenLink: ((url: string) => void) | undefined) {
  const [pending, setPending] = useState<WebLink | undefined>();
  const cancelAndFocus = useEffectEvent(() => {
    setPending(undefined);
    heading.current?.focus();
  });
  useEffect(() => {
    if (pending === undefined) return;
    const onKey = (event: KeyboardEvent) => {
      if (event.key === "Escape" && !event.defaultPrevented) cancelAndFocus();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [pending]);
  return {
    pending,
    /** A link was pasted: ask about it. */
    ask: setPending,
    /** Cancel or Escape: drops the waiting link and moves the focus to the heading. */
    cancel: () => cancelAndFocus(),
    /** Drops the waiting link, as a file chosen instead does; the file's own handling decides where the focus goes. */
    clear: () => setPending(undefined),
    /** Yes: hand the address on. */
    open: (url: string) => {
      setPending(undefined);
      onOpenLink?.(url);
    },
    /** An `http:` link, tried as `https:`: ask about the `https:` address instead. */
    secure: (insecure: WebLink) => setPending({ url: secured(insecure.url), secure: true }),
  };
}

/** What the zone shows while nothing is pasted: where to drop or paste, Choose a file, and why the last file was refused. */
function IdleZone({
  links,
  keys,
  problem,
  onChoose,
}: {
  links: boolean;
  keys: KeyPlatform;
  problem: string;
  onChoose: () => void;
}): ReactNode {
  return (
    <>
      <Icon name="file" size={22} />
      <p className="paper-open-drop">{message("reader.open.drop")}</p>
      <p className="paper-open-hint">
        {message(links ? "reader.open.pasteOrLink" : "reader.open.paste")} <ShortcutChip keys={PASTE} platform={keys} />
      </p>
      <Button variant="primary" onPress={onChoose}>
        {message("reader.open.choose")}
      </Button>
      {problem === "" ? null : (
        <p role="alert" className="paper-open-problem">
          <Icon name="warning" size={16} />
          {problem}
        </p>
      )}
    </>
  );
}

/**
 * What the zone says after a link is pasted: where the file would come from, and Open or Cancel.
 * An `http:` link is refused, with the same address over `https:` offered instead. Nothing has been
 * requested yet.
 */
function PastedLink({
  link,
  keys,
  onOpen,
  onSecure,
  onCancel,
}: {
  link: WebLink;
  keys: KeyPlatform;
  onOpen: (url: string) => void;
  onSecure: (link: WebLink) => void;
  onCancel: () => void;
}): ReactNode {
  const { host } = new URL(link.url);
  const question = link.secure ? openQuestion(link.url, host) : message("reader.open.link.insecure");
  return (
    <>
      <Icon name={link.secure ? "link" : "warning"} size={22} />
      <p className="paper-open-drop paper-open-question" role="status">
        <strong>{question}</strong>
      </p>
      <p className="paper-open-hint paper-open-address">{link.url}</p>
      <div className="paper-open-actions">
        {link.secure ? (
          <Button variant="primary" autoFocus onPress={() => onOpen(link.url)}>
            {message("reader.open.link.open")} <ShortcutChip keys={ENTER} platform={keys} />
          </Button>
        ) : (
          <Button variant="primary" autoFocus onPress={() => onSecure(link)}>
            {message("reader.open.link.secure")}
          </Button>
        )}
        <Button variant="outline" onPress={onCancel}>
          {message("reader.open.link.cancel")} <ShortcutChip keys={ESCAPE} platform={keys} />
        </Button>
      </div>
    </>
  );
}

/**
 * The overlay over the whole window while files are dragged over it, saying what a drop will do.
 * A shell whose OS reports drags itself (the desktop reader) shows it over any screen.
 */
export function DropOverlay({ children }: { children: ReactNode }): ReactNode {
  return (
    <div className="paper-open-overlay" aria-hidden="true">
      {children}
    </div>
  );
}

/** What the window's drags, drops and pastes are passed to. */
interface IntakeHandlers {
  drops: boolean;
  onDragging: (dragging: boolean) => void;
  onFiles: (data: DataTransfer) => void;
  /** A link pasted on its own, when links are taken. */
  onLink: ((link: WebLink) => void) | undefined;
}

/**
 * The paste listener: a copied file opens, a link pasted on its own is passed on to be asked about,
 * and anything else (text, or a link pasted into a field) is left to the page.
 */
function pasteListener(handlers: IntakeHandlers): (event: ClipboardEvent) => void {
  return (event) => {
    const data = event.clipboardData;
    if (data === null) return;
    if (data.types.includes("Files")) {
      event.preventDefault();
      handlers.onFiles(data);
      return;
    }
    if (handlers.onLink === undefined || inTextField(event.target)) return;
    const link = linkIn(data.getData("text/plain"));
    if (link === undefined) return;
    event.preventDefault();
    handlers.onLink(link);
  };
}

/**
 * Listens on `target` for files dragged over it, dropped on it (unless `drops` is false) or pasted
 * into it. `onDragging` follows whether files are over the window (enter and leave events come for
 * every child, so they are counted); `onFiles` gets each drop's or paste's transfer. Returns the
 * unsubscribe.
 */
function listenForFiles(target: Window, handlers: IntakeHandlers): () => void {
  let depth = 0;
  const files = (data: DataTransfer | null): data is DataTransfer => data?.types.includes("Files") === true;
  const enter = (event: DragEvent) => {
    if (!files(event.dataTransfer)) return;
    depth += 1;
    handlers.onDragging(true);
  };
  const over = (event: DragEvent) => {
    if (files(event.dataTransfer)) event.preventDefault();
  };
  const leave = (event: DragEvent) => {
    if (!files(event.dataTransfer)) return;
    depth = Math.max(0, depth - 1);
    if (depth === 0) handlers.onDragging(false);
  };
  const drop = (event: DragEvent) => {
    if (!files(event.dataTransfer)) return;
    event.preventDefault();
    depth = 0;
    handlers.onDragging(false);
    handlers.onFiles(event.dataTransfer);
  };
  const paste = pasteListener(handlers);
  const dragging = [
    ["dragenter", enter],
    ["dragover", over],
    ["dragleave", leave],
    ["drop", drop],
  ] as const;
  const listeners = [...(handlers.drops ? dragging : []), ["paste", paste] as const];
  for (const [type, listener] of listeners) target.addEventListener(type, listener as EventListener);
  return () => {
    for (const [type, listener] of listeners) target.removeEventListener(type, listener as EventListener);
  };
}

/** Whether `target` is somewhere text is typed, which keeps what is pasted into it. */
function inTextField(target: EventTarget | null): boolean {
  return (
    target instanceof HTMLElement && (target.isContentEditable || /^(input|textarea|select)$/i.test(target.tagName))
  );
}

/** Why `file` can't be opened from the home screen, or undefined when it can. */
async function refusal(file: PlatformFile): Promise<string | undefined> {
  try {
    return (await looksLikePdf(file)) ? undefined : message("reader.open.notPdf");
  } catch {
    return message("reader.open.unreadable");
  }
}

/**
 * Whether `file` looks like a PDF: named `.pdf`, or with "%PDF-" in its first 1,024 bytes (ISO
 * 32000-2 §7.5.2 allows leading bytes). A `.pdf` without a header still goes to the reader, which
 * repairs what it can (ADR 0003, `missing-header`).
 */
async function looksLikePdf(file: PlatformFile): Promise<boolean> {
  if (/\.pdf$/i.test(file.name)) return true;
  const head = await file.read(0, Math.min(1024, file.size));
  return String.fromCharCode(...head).includes("%PDF-");
}

/** "Open q3.pdf from example.com?", or "Open the page at example.com?" for an address that names no file. */
function openQuestion(url: string, host: string): string {
  const name = fileNameIn(url);
  return name === undefined
    ? message("reader.open.link.askPage", { host })
    : message("reader.open.link.ask", { name, host });
}
