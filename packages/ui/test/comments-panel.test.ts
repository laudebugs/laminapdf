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

// Select all shown ticks what the counts include, and a hidden row says it is one
// (https://github.com/laudebugs/laminapdf/issues/983).
describe("a hidden comment's row", () => {
  const SEEN: CommentThreadItem = { ...HIDDEN, id: "a2", note: "In sight", hidden: false };
  const both = { total: 1, open: 1, groups: [{ title: undefined, threads: [HIDDEN, SEEN] }] };
  /** The "Select all shown" checkbox's markup: the label holding those words. */
  const selectAll = (html: string) => html.match(/<label(?:(?!<\/label>).)*Select all shown/s)?.[0] ?? "";

  it("says Hidden, and no other row does", () => {
    expect(render(both).match(/>Hidden</g)).toHaveLength(1);
  });

  it("leaves Select all shown ticked once every counted comment is, though it isn't", () => {
    const html = selectAll(render({ ...both, selected: new Set(["a2"]) }));
    expect(html).toContain('data-selected="true"');
    expect(html).not.toContain("data-indeterminate");
  });

  it("ticked by hand leaves Select all shown mixed, and counts in the footer", () => {
    const html = render({ ...both, selected: new Set(["a1"]) });
    expect(selectAll(html)).toContain('data-indeterminate="true"');
    expect(html).toContain("1 selected");
  });

  it("alone gives Select all shown nothing to tick", () => {
    expect(selectAll(render({}))).toContain('data-disabled="true"');
  });
});

describe("the Comments panel while its threads are read", () => {
  it("shows skeleton cards, hidden from screen readers, and one status outside them, with no count or list", () => {
    const html = render({ loading: true });
    expect(html.match(/role="status"/g)).toHaveLength(1);
    expect(html).toMatch(
      /class="paper-skeletons[^"]*"[^>]*aria-hidden="true"|aria-hidden="true"[^>]*class="paper-skeletons/,
    );
    expect(html).not.toContain("0 comments");
    expect(html).not.toContain("Out of sight");
  });

  it("keeps the same single status once they are read", () => {
    const html = render({ loading: false });
    expect(html.match(/role="status"/g)).toHaveLength(1);
    expect(html).not.toContain("paper-skeletons");
  });
});
