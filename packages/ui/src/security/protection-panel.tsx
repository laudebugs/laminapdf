// How the open file is protected (G.11; Paper G06's status-bar security item and design language
// §7.11's details panel): the item at the right of the status bar, "Protected · AES-256 · opened
// with the open password", which opens the panel docked beside the page (a sheet on a phone). The
// panel lists the security handler, its revision, the ciphers, the key length, the limits, the
// document information and which password opened the file, never a key, with Change passwords or
// limits…, Remove protection… and, while limits bind, Enter the permissions password….
//
// Both say what the next save writes first: a protect waiting for the save ("Protected when
// saved", with its limits), a removal ("Protection removed when saved").

import type { ReactNode } from "react";
import { Button } from "../components/button.js";
import { Notice } from "../components/notice.js";
import { StatusBarItem } from "../components/status-bar.js";
import { laterMessage } from "../later-messages.js";
import { usePhoneLayout } from "../overlays/dialog.js";
import { BottomSheet } from "../overlays/sheet.js";
import { DockedPanel } from "../reader/docked-panel.js";
import { inspectorFacts, needsPermissionsPassword, type ProtectionFact, pendingFacts, statusLine } from "./protect.js";
import type { ProtectionNow } from "./protect-flow.js";

/** Props of `ProtectionStatus`. */
export interface ProtectionStatusProps {
  readonly now: ProtectionNow | undefined;
  /** The permissions password was given after the file opened. */
  readonly given?: boolean;
  /** Whether the panel shows: the item is pressed then. */
  readonly expanded: boolean;
  /** Opens the panel, or closes it while it shows. */
  readonly onPress: () => void;
}

/** The status bar's security item, while the file is protected or a change of protection waits for the save. */
export function ProtectionStatus({ now, given, expanded, onPress }: ProtectionStatusProps): ReactNode {
  const line = now === undefined ? undefined : statusLine(now, given === true);
  if (line === undefined) return null;
  return (
    <StatusBarItem icon="lock" aria-expanded={expanded} onPress={onPress}>
      {line}
    </StatusBarItem>
  );
}

/** Props of `ProtectionPanel`. */
export interface ProtectionPanelProps {
  readonly now: ProtectionNow | undefined;
  /** The permissions password was given after the file opened. */
  readonly given?: boolean;
  readonly isOpen: boolean;
  /** The file's name, under the title. */
  readonly fileName: string;
  /** Change passwords or limits…. */
  readonly onChange: () => void;
  /** Remove protection…. */
  readonly onRemove: () => void;
  /** Enter the permissions password…, which lifts the limits while the file is open. */
  readonly onPermit?: () => void;
  /** The close button, Escape, or the sheet dismissed. */
  readonly onClose: () => void;
}

/** A list of facts under its heading, when it has one. */
function Facts({ facts, heading }: { readonly facts: readonly ProtectionFact[]; readonly heading?: string }) {
  return (
    <>
      {heading === undefined ? null : <h3 className="paper-protect-facts-heading">{heading}</h3>}
      <dl className="paper-protect-facts">
        {facts.map((fact) => (
          <div key={fact.label}>
            <dt>{fact.label}</dt>
            <dd>{fact.value}</dd>
          </div>
        ))}
      </dl>
    </>
  );
}

/** The facts and the actions: the protection the next save writes first, then the file's now. */
function Body(props: ProtectionPanelProps): ReactNode {
  const { now } = props;
  if (now === undefined || (now.info === undefined && now.pending === undefined)) return null;
  const { info, pendingChoices } = now;
  const limited = info !== undefined && needsPermissionsPassword(info);
  return (
    <div className="paper-protect-panel">
      {now.pending === undefined ? null : (
        <Notice tone="neutral" title={laterMessage(now.pending === "remove" ? "remove.pending" : "protect.pending")} />
      )}
      {pendingChoices === undefined ? null : (
        <Facts
          facts={pendingFacts(pendingChoices)}
          {...(info === undefined ? {} : { heading: laterMessage("protect.panel.whenSaved") })}
        />
      )}
      {info === undefined ? null : (
        <Facts
          facts={inspectorFacts(info, now.needsPassword, props.given === true)}
          {...(pendingChoices === undefined ? {} : { heading: laterMessage("protect.panel.now") })}
        />
      )}
      <Actions {...props} limited={limited} protectedNow={info !== undefined} />
    </div>
  );
}

/** Enter the permissions password… while limits bind, Change passwords or limits…, and Remove protection… while the file is protected. */
function Actions(
  props: ProtectionPanelProps & { readonly limited: boolean; readonly protectedNow: boolean },
): ReactNode {
  return (
    <div className="paper-protect-panel-actions">
      {props.limited && props.onPermit !== undefined ? (
        <Button size={30} onPress={props.onPermit}>
          {laterMessage("permit.open")}
        </Button>
      ) : null}
      <Button size={30} onPress={props.onChange}>
        {laterMessage("remove.change")}
      </Button>
      {props.protectedNow ? (
        <Button size={30} variant="danger" onPress={props.onRemove}>
          {laterMessage("protect.panel.remove")}
        </Button>
      ) : null}
    </div>
  );
}

/** The panel, docked; on a phone, a sheet. */
export function ProtectionPanel(props: ProtectionPanelProps): ReactNode {
  const phone = usePhoneLayout(props.isOpen);
  if (phone) {
    return (
      <BottomSheet
        isOpen={props.isOpen}
        onOpenChange={(open) => {
          if (!open) props.onClose();
        }}
        title={laterMessage("protect.panel.title")}
        description={props.fileName}
        defaultDetent="large"
        closeLabel={laterMessage("protect.panel.close")}
      >
        <Body {...props} />
      </BottomSheet>
    );
  }
  if (!props.isOpen) return null;
  return (
    <DockedPanel
      title={laterMessage("protect.panel.title")}
      subtitle={props.fileName}
      closeLabel={laterMessage("protect.panel.close")}
      onClose={props.onClose}
    >
      <Body {...props} />
    </DockedPanel>
  );
}
