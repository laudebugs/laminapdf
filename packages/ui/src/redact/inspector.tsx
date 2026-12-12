// The inspector of a redaction mark (Paper G08), docked while Redact mode has one selected: the
// marked text in quotes (the session's own document text, shown here only), Text shown in the box,
// Box colour, the note that marking removes nothing, Accept and Reject, and Delete mark. Each
// change is one edit, made by the app.

import { type ReactNode, useRef } from "react";
import { Button } from "../components/button.js";
import { TextInput } from "../components/field.js";
import { chooseOnPress, PressedGroup } from "../components/pressed-group.js";
import { ToggleButton } from "../components/toggle.js";
import { laterMessage } from "../later-messages.js";
import { type RedactReview, type RedactRow, rowName } from "./review-panel.js";

/** The fills a mark's box can take. */
export const REDACT_FILLS = ["black", "white"] as const;

/** One of them. */
export type RedactFill = (typeof REDACT_FILLS)[number];

/** Props of `RedactInspector`. */
export interface RedactInspectorProps {
  readonly row: RedactRow;
  /** "Page 2". */
  readonly context: string;
  /** The text shown in the box once applied; empty for none. */
  readonly overlayText: string;
  /** The box's fill, or undefined for another colour (a mark another app made). */
  readonly fill: RedactFill | undefined;
  /** Why the mark can't change, when it can't. */
  readonly locked?: string;
  /** Sets the text shown in the box; empty removes it. */
  readonly onOverlayText: (text: string) => void;
  /** Sets the box's fill. */
  readonly onFill: (fill: RedactFill) => void;
  /** Sets the mark's state: pressing a pressed Accept or Reject takes it back to review. */
  readonly onReview: (state: RedactReview) => void;
  /** Deletes the mark (Delete mark). */
  readonly onDelete: () => void;
}

/** Text shown in the box: set when the field loses the focus or on Enter. */
function OverlayField(props: { value: string; disabled: boolean; onCommit: (text: string) => void }): ReactNode {
  const sent = useRef(props.value);
  const commit = (text: string) => {
    if (text === sent.current) return;
    sent.current = text;
    props.onCommit(text);
  };
  return (
    <TextInput
      key={props.value}
      label={laterMessage("redact.overlay")}
      description={laterMessage("redact.overlay.help")}
      defaultValue={props.value}
      maxLength={256}
      isDisabled={props.disabled}
      onBlur={(event) => commit((event.target as HTMLInputElement).value)}
      onKeyDown={(event) => {
        if (event.key === "Enter") commit((event.target as HTMLInputElement).value);
      }}
    />
  );
}

/** The inspector's content. */
export function RedactInspector(props: RedactInspectorProps): ReactNode {
  const { row } = props;
  const disabled = props.locked !== undefined;
  const name = rowName(row);
  const colour = laterMessage("redact.colour");
  const review = (state: "accepted" | "rejected") => (on: boolean) => props.onReview(on ? state : "toReview");
  return (
    <div className="paper-comment-inspector paper-redact-inspector">
      <header className="paper-comment-inspector-head">
        <h2 className="paper-comment-inspector-title">{laterMessage("redact.inspector")}</h2>
        <p className="paper-comment-inspector-context">{props.context}</p>
      </header>
      <blockquote className="paper-redact-quote">{name}</blockquote>
      <p className="paper-redact-state">{laterMessage(`redact.stateLine.${row.review}`)}</p>
      {props.locked === undefined ? null : <p className="paper-comment-inspector-locked">{props.locked}</p>}
      <OverlayField value={props.overlayText} disabled={disabled} onCommit={props.onOverlayText} />
      <div className="paper-field">
        <span className="paper-field-label" aria-hidden="true">
          {colour}
        </span>
        <PressedGroup label={colour} className="paper-comment-border">
          {REDACT_FILLS.map((fill) => (
            <ToggleButton
              key={fill}
              icon={{ swatch: fill }}
              isSelected={props.fill === fill}
              isDisabled={disabled}
              onChange={chooseOnPress(fill, props.onFill)}
            >
              {laterMessage(`redact.colour.${fill}`)}
            </ToggleButton>
          ))}
        </PressedGroup>
      </div>
      <p className="paper-redact-note">{laterMessage("redact.note")}</p>
      <div className="paper-redact-inspector-actions">
        <ToggleButton
          icon="check"
          isSelected={row.review === "accepted"}
          isDisabled={disabled}
          aria-label={laterMessage("redact.accept.named", { name })}
          onChange={review("accepted")}
        >
          {laterMessage("redact.accept")}
        </ToggleButton>
        <ToggleButton
          icon="close"
          isSelected={row.review === "rejected"}
          isDisabled={disabled}
          aria-label={laterMessage("redact.reject.named", { name })}
          onChange={review("rejected")}
        >
          {laterMessage("redact.reject")}
        </ToggleButton>
      </div>
      <Button size={30} variant="danger" icon="delete" isDisabled={disabled} onPress={props.onDelete}>
        {laterMessage("redact.delete")}
      </Button>
    </div>
  );
}
