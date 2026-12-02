// How the open file is protected (G.11; Paper G06's status-bar security item and design language
// §7.11's details panel): the item at the right of the status bar, "Protected · AES-256 · opened
// with the open password", which opens the panel docked beside the page (a sheet on a phone). The
// panel lists the security handler, its revision, the ciphers, the key length, the limits, the
// document information and which password opened the file, never a key, with Change passwords or
// limits… and Remove protection…, and says when a change waits for the save.

import type { ReactNode } from "react";
import { Button } from "../components/button.js";
import { Notice } from "../components/notice.js";
import { StatusBarItem } from "../components/status-bar.js";
import { laterMessage } from "../later-messages.js";
import { usePhoneLayout } from "../overlays/dialog.js";
import { BottomSheet } from "../overlays/sheet.js";
import { DockedPanel } from "../reader/docked-panel.js";
import { inspectorFacts, statusText } from "./protect.js";
import type { ProtectionNow } from "./protect-flow.js";

/** Props of `ProtectionStatus`. */
export interface ProtectionStatusProps {
  readonly now: ProtectionNow | undefined;
  /** Whether the panel shows: the item is pressed then. */
  readonly expanded: boolean;
  /** Opens the panel, or closes it while it shows. */
  readonly onPress: () => void;
}

/** The status bar's security item, while the file is protected. */
export function ProtectionStatus({ now, expanded, onPress }: ProtectionStatusProps): ReactNode {
  if (now?.info === undefined) return null;
  return (
    <StatusBarItem icon="lock" aria-expanded={expanded} onPress={onPress}>
      {statusText(now.info, now.needsPassword)}
    </StatusBarItem>
  );
}

/** Props of `ProtectionPanel`. */
export interface ProtectionPanelProps {
  readonly now: ProtectionNow | undefined;
  readonly isOpen: boolean;
  /** The file's name, under the title. */
  readonly fileName: string;
  /** Change passwords or limits…. */
  readonly onChange: () => void;
  /** Remove protection…. */
  readonly onRemove: () => void;
  /** The close button, Escape, or the sheet dismissed. */
  readonly onClose: () => void;
}

/** The facts and the actions. */
function Body(props: ProtectionPanelProps): ReactNode {
  const { now } = props;
  if (now?.info === undefined) return null;
  return (
    <div className="paper-protect-panel">
      {now.pending === undefined ? null : (
        <Notice tone="neutral" title={laterMessage(now.pending === "remove" ? "remove.pending" : "protect.pending")} />
      )}
      <dl className="paper-protect-facts">
        {inspectorFacts(now.info, now.needsPassword).map((fact) => (
          <div key={fact.label}>
            <dt>{fact.label}</dt>
            <dd>{fact.value}</dd>
          </div>
        ))}
      </dl>
      <div className="paper-protect-panel-actions">
        <Button size={30} onPress={props.onChange}>
          {laterMessage("remove.change")}
        </Button>
        <Button size={30} variant="danger" onPress={props.onRemove}>
          {laterMessage("protect.panel.remove")}
        </Button>
      </div>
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
