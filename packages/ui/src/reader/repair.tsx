// What the reader says about a damaged file (R04). `RepairDetails` is the docked panel behind the
// status bar's "Repaired on open": the notice, one row per kind of repair (a plain sentence over
// its code), the unsupported features found, and Copy details. `OpenFailure` is the page the
// canvas holds when nothing could be recovered, with its primary action focused; `RemoteFailure`
// the page for a link the reader can't open or a host that refuses it.

import { Icon } from "@laminapdf/icons/react";
import { type ReactNode, type Ref, useEffect, useRef, useState } from "react";
import { Button } from "../components/button.js";
import { Notice } from "../components/notice.js";
import { message } from "../messages.js";
import type { ReaderError } from "../state/reader-machine.js";
import { failureSentence, repairSentence } from "./codes.js";
import { DockedPanel } from "./docked-panel.js";

/** One kind of repair: its warning code, how many times it happened and on which pages (1-based). */
export interface RepairKind {
  readonly code: string;
  readonly pages?: readonly number[];
}

/** Props of `RepairDetails`. */
export interface RepairDetailsProps {
  fileName: string;
  /** The repairs, one entry per warning code, in the order to show them. */
  repairs: readonly RepairKind[];
  /** Unsupported features found, each a sentence: "This file contains JavaScript. Lamina PDF never runs it." */
  notRun?: readonly string[];
  /** Closes the panel; the shell puts focus back on the status bar's notice. */
  onClose: () => void;
  /** Copies the codes, counts and version as text. */
  onCopy: () => void;
}

/** How many kinds show before "Show all". */
const SHOWN = 5;

/** The repair details panel, for the inspector slot. Escape closes it. */
export function RepairDetails({ fileName, repairs, notRun = [], onClose, onCopy }: RepairDetailsProps): ReactNode {
  const [all, setAll] = useState(false);
  const firstMore = useRef<HTMLLIElement>(null);
  const shown = all ? repairs : repairs.slice(0, SHOWN);
  // "Show all" goes away once pressed: focus moves to the first row it revealed.
  useEffect(() => {
    if (all) firstMore.current?.focus();
  }, [all]);
  return (
    <DockedPanel
      title={message("repair.title")}
      subtitle={fileName}
      closeLabel={message("repair.close")}
      onClose={onClose}
    >
      <Notice tone="warning" title={message("repair.notice.title")}>
        {message("repair.notice.body")}
      </Notice>
      <h3 className="paper-repair-overline">{message("repair.done")}</h3>
      <ul className="paper-repair-list">
        {shown.map((repair, index) => (
          <li
            key={repair.code}
            className="paper-repair-row"
            {...(index === SHOWN ? { ref: firstMore, tabIndex: -1 } : {})}
          >
            <span>{repairSentence(repair.code)}</span>
            <code className="paper-repair-code">
              {repair.pages === undefined || repair.pages.length === 0
                ? repair.code
                : `${repair.code} · ${message("repair.pages", { pages: repair.pages.join(", ") })}`}
            </code>
          </li>
        ))}
      </ul>
      {all || repairs.length <= SHOWN ? null : (
        <Button variant="ghost" onPress={() => setAll(true)}>
          {message("repair.showAll", { count: repairs.length })}
        </Button>
      )}
      {notRun.length === 0 ? null : (
        <>
          <h3 className="paper-repair-overline">{message("repair.notRun")}</h3>
          <ul className="paper-repair-list">
            {notRun.map((sentence) => (
              <li key={sentence} className="paper-repair-row">
                {sentence}
              </li>
            ))}
          </ul>
        </>
      )}
      <div className="paper-repair-actions">
        <Button icon="copy" onPress={onCopy}>
          {message("repair.copy")}
        </Button>
      </div>
    </DockedPanel>
  );
}

/** Props of `OpenFailure`. */
export interface OpenFailureProps {
  /** Why the document couldn't open. */
  error: ReaderError;
  /** A note after the code, such as how much was read: "1.8 MB read". */
  detail?: string;
  /** Back to the home screen to choose another file. */
  onTryAnother: () => void;
  /** Copies the error's details as text. */
  onCopy: () => void;
}

/** The page the canvas holds when a document can't be opened; announced, its primary action focused. */
export function OpenFailure({ error, detail, onTryAnother, onCopy }: OpenFailureProps): ReactNode {
  const page = useRef<HTMLDivElement>(null);
  // Focus goes to Try another file, the primary action, whenever a new failure shows.
  // biome-ignore lint/correctness/useExhaustiveDependencies: runs again for each new failure's code
  useEffect(() => {
    page.current?.querySelector<HTMLElement>(".paper-button[data-variant='primary']")?.focus();
  }, [error.code]);
  return (
    <div ref={page} role="alert" className="paper-failure">
      <Icon name="warning" size={32} />
      <h2 className="paper-failure-title">{message("failure.title")}</h2>
      <p className="paper-failure-body">{failureSentence(error.code)}</p>
      <p className="paper-failure-code">{detail === undefined ? error.code : `${error.code} · ${detail}`}</p>
      <div className="paper-failure-actions">
        <Button variant="primary" onPress={onTryAnother}>
          {message("failure.tryAnother")}
        </Button>
        <Button icon="copy" onPress={onCopy}>
          {message("failure.copy")}
        </Button>
      </div>
    </div>
  );
}

/**
 * Why a link's document can't be opened: the host refused to let this page read it (`cors`,
 * which the browser can't tell apart from being offline), or the link's address is unusable.
 */
export type RemoteFailureReason = "cors" | "web-page" | "not-pdf" | LinkProblem;

/** Why a link's address is unusable, before any request is made. */
export type LinkProblem = "not-encoded" | "not-absolute" | "insecure" | "scheme";

/** Props of `RemoteFailure`. */
export interface RemoteFailureProps {
  reason: RemoteFailureReason;
  /** The document's address (`cors`): shown, and opened in a new tab with no referrer. */
  url?: string;
  /** Tries the link again (`cors`). */
  onRetry?: () => void;
  /** Opens the file picker, for the copy the user downloaded (`cors`). */
  onChooseFile: () => void;
  /** Back to the home screen (an unusable link). */
  onHome?: () => void;
}

/** `url` with its host in bold, as the address box shows it. */
function Address({ url }: { url: string }): ReactNode {
  let host: string;
  try {
    host = new URL(url).host;
  } catch {
    return <p className="paper-failure-code paper-failure-address">{url}</p>;
  }
  // The parsed host is normalised (lower case, punycode, no default port): when the address
  // writes it otherwise, the address shows unbolded rather than cut in the wrong place.
  const at = url.indexOf(host);
  if (at < 0) return <p className="paper-failure-code paper-failure-address">{url}</p>;
  return (
    <p className="paper-failure-code paper-failure-address">
      {url.slice(0, at)}
      <strong>{host}</strong>
      {url.slice(at + host.length)}
    </p>
  );
}

/**
 * The page for an address that answered, but not with a PDF: a web page (which opens in a new tab
 * from here, as the site shows it) or a file that doesn't start as a PDF does. Nothing was run or kept.
 */
function NotAPdfPage({
  ref,
  reason,
  url,
  onHome,
}: {
  ref: Ref<HTMLDivElement>;
  reason: "web-page" | "not-pdf";
  url: string | undefined;
  onHome: () => void;
}): ReactNode {
  const webPage = reason === "web-page";
  return (
    <div ref={ref} role="alert" className="paper-failure">
      <Icon name={webPage ? "warning" : "close"} size={32} />
      <h2 className="paper-failure-title">{message(`remote.${reason}.title`)}</h2>
      <p className="paper-failure-body">{message(`remote.${reason}`)}</p>
      {url === undefined ? null : <Address url={url} />}
      <div className="paper-failure-actions">
        {webPage && url !== undefined ? (
          <a
            className="paper-button"
            data-variant="primary"
            data-size={32}
            href={url}
            target="_blank"
            rel="noreferrer noopener"
          >
            {message("remote.cors.open")}
          </a>
        ) : null}
        <Button variant={webPage ? "ghost" : "primary"} onPress={onHome}>
          {message("remote.home")}
        </Button>
      </div>
    </div>
  );
}

/**
 * The page the canvas holds when a link's document can't be opened (R01's "site blocks
 * reading", and an unusable link); announced, its primary action focused.
 */
export function RemoteFailure({ reason, url, onRetry, onChooseFile, onHome }: RemoteFailureProps): ReactNode {
  const page = useRef<HTMLDivElement>(null);
  // biome-ignore lint/correctness/useExhaustiveDependencies: runs again for each new reason
  useEffect(() => {
    page.current?.querySelector<HTMLElement>("[data-variant='primary']")?.focus();
  }, [reason]);
  if (reason === "web-page" || reason === "not-pdf") {
    return <NotAPdfPage ref={page} reason={reason} url={url} onHome={onHome ?? onChooseFile} />; // As for an unusable link: Home where the shell has one, else the picker.
  }
  if (reason !== "cors") {
    return (
      <div ref={page} role="alert" className="paper-failure">
        <Icon name="warning" size={32} />
        <h2 className="paper-failure-title">{message("remote.link.title")}</h2>
        <p className="paper-failure-body">{message(`remote.${reason}`)}</p>
        <div className="paper-failure-actions">
          <Button variant="primary" onPress={onHome ?? onChooseFile}>
            {message("remote.home")}
          </Button>
        </div>
      </div>
    );
  }
  return (
    <div ref={page} role="alert" className="paper-failure">
      <Icon name="warning" size={32} />
      <h2 className="paper-failure-title">{message("remote.cors.title")}</h2>
      <p className="paper-failure-body">{message("remote.cors")}</p>
      {url === undefined ? null : <Address url={url} />}
      <div className="paper-failure-actions">
        {url === undefined ? null : (
          <a
            className="paper-button"
            data-variant="primary"
            data-size={32}
            href={url}
            target="_blank"
            rel="noreferrer noopener"
          >
            {message("remote.cors.open")}
          </a>
        )}
        {onRetry === undefined ? null : (
          <Button variant="ghost" onPress={onRetry}>
            {message("remote.retry")}
          </Button>
        )}
      </div>
      <p className="paper-failure-body">
        {message("remote.cors.downloaded")}{" "}
        <button type="button" className="paper-failure-link" onClick={onChooseFile}>
          {message("remote.cors.choose")}
        </button>
      </p>
    </div>
  );
}
