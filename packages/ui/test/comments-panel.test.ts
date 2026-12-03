import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import type { CommentThreadItem } from "../src/comment/comment-thread.tsx";
import { CommentsPanel, type CommentsPanelProps } from "../src/comment/comments-panel.tsx";

const noop = () => undefined;

const HIDDEN: CommentThreadItem = {
  id: "a1",
  kindLabel: "Rectangle",
  colour: undefined,
  author: "Ada",
  when: undefined,
  status: "open",
  statusBy: undefined,
  checked: false,
  quoted: undefined,
  note: "Out of sight",
  hidden: true,
  replies: [],
};

const PANEL: CommentsPanelProps = {
  total: 0,
  open: 0,
  hiddenCount: 1,
  groups: [{ title: undefined, threads: [HIDDEN] }],
  query: "",
  onQuery: noop,
  sort: "page",
  onSort: noop,
  filters: [],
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

const render = (props: Partial<CommentsPanelProps>) =>
  renderToStaticMarkup(createElement(CommentsPanel, { ...PANEL, ...props }));

// The panel's counts leave hidden comments out (https://github.com/laudebugs/laminapdf/issues/975).
describe("the Comments panel with hidden comments", () => {
  it("lists them under counts that leave them out, though none is left to count", () => {
    const html = render({});
    expect(html).toContain("0 comments · 0 open");
    expect(html).toContain("Out of sight");
    expect(html).not.toContain("No comments yet");
  });

  it("leaves them out of how many are shown", () => {
    const html = render({ total: 1, open: 1, query: "sight" });
    expect(html).toContain("0 of 1 shown");
  });

  it("says there are no comments only for a file with none", () => {
    expect(render({ hiddenCount: 0, groups: [] })).toContain("No comments yet");
  });
});
