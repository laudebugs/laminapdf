// Progress (§7.22): a bar with its label above, determinate when it knows how far along it is and
// indeterminate otherwise (a sliding segment that stands still under reduced motion), and the
// skeleton blocks that stand in for content while it loads: still blocks in the shape of what
// they replace, which fade in only if the read takes a moment, and one spoken status per panel
// (docs/guidelines/motion.md §5).

import { type CSSProperties, type ReactNode, useEffect, useRef } from "react";
import { ProgressBar as AriaProgressBar, Label } from "react-aria-components";

/** Props of `ProgressBar`. */
export interface ProgressBarProps {
  /** The visible label: "Saving…". The percentage follows it when the bar is determinate. */
  label: string;
  /** How far along, from 0 to 100; leave it out while that isn't known. */
  value?: number;
}

/** A progress bar (`role="progressbar"`): `aria-valuenow` is set when `value` is given. */
export function ProgressBar({ label, value }: ProgressBarProps): ReactNode {
  return (
    <AriaProgressBar className="paper-progress" value={value ?? 0} isIndeterminate={value === undefined}>
      {({ percentage, valueText, isIndeterminate }) => (
        <>
          <span className="paper-progress-label">
            <Label>{label}</Label>
            {isIndeterminate ? null : <span>{valueText}</span>}
          </span>
          <span className="paper-progress-track">
            <span className="paper-progress-fill" style={{ "--progress": `${percentage ?? 0}%` } as CSSProperties} />
          </span>
        </>
      )}
    </AriaProgressBar>
  );
}

/** Props of `Skeleton`. */
export interface SkeletonProps {
  /** The block's width as a CSS length or percentage; the whole line when left out. */
  inlineSize?: string;
  /** The block's height; one line of text when left out. */
  blockSize?: string;
}

/**
 * A placeholder block while content loads. It is hidden from assistive technology, so mark the
 * region that holds it `aria-busy="true"` until the content arrives.
 */
export function Skeleton({ inlineSize, blockSize }: SkeletonProps): ReactNode {
  return <span className="paper-skeleton" aria-hidden="true" style={{ inlineSize, blockSize }} />;
}

/** Props of `Skeletons`. */
export interface SkeletonsProps {
  /** The skeleton blocks, laid out as the content they stand in for. */
  children: ReactNode;
  /** The class of the content's own container, so the blocks take its layout. */
  className?: string;
}

/**
 * The placeholders of a panel that is loading: a busy region hidden from assistive technology,
 * which fades in after `duration-skeleton-delay`, so a quick read never flashes it. The panel's
 * one announcement is a `LoadingStatus` outside it.
 */
export function Skeletons({ children, className }: SkeletonsProps): ReactNode {
  const classes = className === undefined ? "paper-skeletons" : `paper-skeletons ${className}`;
  return (
    <div className={classes} aria-busy="true" aria-hidden="true">
      {children}
    </div>
  );
}

/** Props of `LoadingStatus`. */
export interface LoadingStatusProps {
  /** Whether the panel is loading: the status says `label` while it is, and nothing after. */
  loading: boolean;
  /** The panel's one announcement: "Loading the outline". */
  label: string;
}

/**
 * A panel's loading announcement, a polite status. A screen reader speaks a change to a live
 * region that already exists, not the text a new one mounts with, so it mounts empty and the
 * words are put in after. Keep it mounted while the panel shows, loading or loaded, outside the
 * `Skeletons`.
 */
export function LoadingStatus({ loading, label }: LoadingStatusProps): ReactNode {
  const region = useRef<HTMLSpanElement>(null);
  const words = loading ? label : "";
  // Written after the commit (React renders no children here), so the first paint has the empty region.
  useEffect(() => {
    if (region.current !== null) region.current.textContent = words;
  }, [words]);
  return <span ref={region} role="status" className="paper-visually-hidden" />;
}
