// The capability page (O05): what Lamina PDF reads, writes and round-trips on each surface, as
// its tests prove, from the matrix the app bundles when it is built (no request). A search, a
// group and the shown columns filter it; they are kept per viewer in platform storage. One real
// table, a row group per group of operations, badges that say their status in words.

import type { IconName } from "@laminapdf/icons";
import { type ReactNode, useEffect, useId, useState } from "react";
import { Badge } from "../components/badge.js";
import { Button } from "../components/button.js";
import { EmptyState } from "../components/empty-state.js";
import { Select, TextInput } from "../components/field.js";
import { ToggleButton } from "../components/toggle.js";
import { type LaterMessageId, laterCountMessage, laterMessage } from "../later-messages.js";
import { usePlatform } from "../platform/context.js";
import {
  type CapabilityFilter,
  type CapabilityGroup,
  type CapabilityMatrix,
  type CapabilityStatus,
  type CapabilitySurface,
  filterMatrix,
  NO_FILTER,
  SURFACES,
  storedFilter,
} from "./capabilities.js";

/** Where the filters are kept. */
const STORAGE_KEY = "capabilities.filter";

/** Each surface's icon in the Show filters. */
const SURFACE_ICON: Readonly<Record<CapabilitySurface, IconName>> = {
  core: "cube",
  pdf: "file",
  web: "globe",
  desktop: "laptop",
};

const SURFACE_LABEL: Readonly<Record<CapabilitySurface, LaterMessageId>> = {
  core: "capabilities.surface.core",
  pdf: "capabilities.surface.pdf",
  web: "capabilities.surface.web",
  desktop: "capabilities.surface.desktop",
};

/** What each status means, in the legend. */
const STATUS_MEANS: Readonly<Record<CapabilityStatus, LaterMessageId>> = {
  "round-trip": "capabilities.status.roundTrip.means",
  write: "capabilities.status.write.means",
  read: "capabilities.status.read.means",
  unsupported: "capabilities.status.unsupported.means",
};

const STATUS_LABEL: Readonly<Record<CapabilityStatus, LaterMessageId>> = {
  "round-trip": "capabilities.status.roundTrip",
  write: "capabilities.status.write",
  read: "capabilities.status.read",
  unsupported: "capabilities.status.unsupported",
};

/** A status as its badge: round-trip positive with a check, write accent, read neutral, unsupported dashed. */
function StatusBadge({ status }: { status: CapabilityStatus | "n/a" | null }): ReactNode {
  if (status === null) {
    return (
      <span className="paper-capability-none" title={laterMessage("capabilities.status.none")}>
        <span aria-hidden="true">—</span>
        <span className="paper-visually-hidden">{laterMessage("capabilities.status.none")}</span>
      </span>
    );
  }
  if (status === "n/a")
    return <span className="paper-capability-none">{laterMessage("capabilities.status.notTargeted")}</span>;
  const label = laterMessage(STATUS_LABEL[status]);
  switch (status) {
    case "round-trip":
      return (
        <Badge tone="positive" icon="check">
          {label}
        </Badge>
      );
    case "write":
      return <Badge tone="accent">{label}</Badge>;
    case "unsupported":
      return (
        <span className="paper-capability-unsupported">
          <Badge>{label}</Badge>
        </span>
      );
    default:
      return <Badge>{label}</Badge>;
  }
}

/** Props of `CapabilityPage`. */
export interface CapabilityPageProps {
  readonly matrix: CapabilityMatrix;
  /** The app's version, in the provenance line. */
  readonly version: string;
  /** Back's label: "Back to Q3-board-report.pdf", or back to the reader. */
  readonly backLabel: string;
  /** Leaves the page, back to where Help opened it. */
  readonly onBack: () => void;
  /** "How statuses are tested": opens the matrix's own page. */
  readonly onHowTested: () => void;
}

/** The page's filters, kept per viewer in platform storage (O05). */
function useStoredFilter(matrix: CapabilityMatrix): [CapabilityFilter, (next: CapabilityFilter) => void] {
  const platform = usePlatform();
  const [filter, setFilterState] = useState<CapabilityFilter>(NO_FILTER);
  useEffect(() => {
    let live = true;
    platform.storage.get(STORAGE_KEY).then(
      (stored) => {
        // A filter the viewer set before the stored one arrived wins over it.
        if (live && stored !== undefined)
          setFilterState((now) => (now === NO_FILTER ? storedFilter(stored, matrix) : now));
      },
      () => undefined,
    );
    return () => {
      live = false;
    };
  }, [platform, matrix]);
  const setFilter = (next: CapabilityFilter) => {
    setFilterState(next);
    // Kept for this viewer only; where storage is blocked the filters last until the page closes.
    platform.storage.set(STORAGE_KEY, next).catch(() => undefined);
  };
  return [filter, setFilter];
}

/** The search, the group and the columns to show: a search landmark. */
function Filters({
  matrix,
  filter,
  onChange,
}: {
  matrix: CapabilityMatrix;
  filter: CapabilityFilter;
  onChange: (next: CapabilityFilter) => void;
}): ReactNode {
  return (
    <search className="paper-capability-filters" aria-label={laterMessage("capabilities.filters")}>
      <TextInput
        type="search"
        label={laterMessage("capabilities.search")}
        value={filter.query}
        onChange={(query) => onChange({ ...filter, query })}
      />
      <Select
        label={laterMessage("capabilities.group")}
        options={[
          { value: "all", label: laterMessage("capabilities.group.all") },
          ...matrix.groups.map((g) => ({ value: g.id, label: `${g.id} · ${g.name}` })),
        ]}
        value={filter.group}
        onChange={(group) => onChange({ ...filter, group })}
      />
      {/* biome-ignore lint/a11y/useSemanticElements: a group of toggle buttons, not one form value. */}
      <div className="paper-capability-show" role="group" aria-label={laterMessage("capabilities.show")}>
        <span className="paper-field-label" aria-hidden="true">
          {laterMessage("capabilities.show")}
        </span>
        {SURFACES.map((s) => (
          <ToggleButton
            key={s}
            icon={SURFACE_ICON[s]}
            isSelected={filter.surfaces.includes(s)}
            onChange={(on) =>
              onChange({ ...filter, surfaces: SURFACES.filter((x) => (x === s ? on : filter.surfaces.includes(x))) })
            }
          >
            {laterMessage(SURFACE_LABEL[s])}
          </ToggleButton>
        ))}
      </div>
    </search>
  );
}

/** The table: a row group per group of operations, a column per shown surface. */
function MatrixTable({
  groups,
  surfaces,
  caption,
}: {
  groups: readonly CapabilityGroup[];
  surfaces: readonly CapabilitySurface[];
  caption: string;
}): ReactNode {
  return (
    <div className="paper-capability-table-box">
      <table className="paper-capability-table">
        <caption>{caption}</caption>
        <thead>
          <tr>
            <th scope="col">{laterMessage("capabilities.column.id")}</th>
            <th scope="col">{laterMessage("capabilities.column.operation")}</th>
            {surfaces.map((s) => (
              <th key={s} scope="col">
                {laterMessage(SURFACE_LABEL[s])}
              </th>
            ))}
            <th scope="col">{laterMessage("capabilities.column.target")}</th>
          </tr>
        </thead>
        {groups.map((group) => (
          <tbody key={group.id}>
            <tr>
              <th scope="rowgroup" colSpan={surfaces.length + 3} className="paper-capability-group">
                {`${group.id} · ${group.name}`}
              </th>
            </tr>
            {group.ops.map((op) => (
              <tr key={op.id}>
                <td className="paper-capability-id">{op.id}</td>
                <th scope="row">{op.name}</th>
                {surfaces.map((s) => (
                  <td key={s}>
                    <StatusBadge status={op.surfaces[s]} />
                  </td>
                ))}
                <td>
                  {laterMessage("capabilities.target", {
                    round: op.round,
                    status: laterMessage(STATUS_LABEL[op.target]),
                  })}
                </td>
              </tr>
            ))}
          </tbody>
        ))}
      </table>
    </div>
  );
}

/** The capability page, filling the window. */
export function CapabilityPage({ matrix, version, backLabel, onBack, onHowTested }: CapabilityPageProps): ReactNode {
  const [filter, setFilter] = useStoredFilter(matrix);
  const headingId = useId();
  const total = matrix.groups.reduce((n, g) => n + g.ops.length, 0);
  const shown = filterMatrix(matrix, filter);
  const caption = laterMessage("capabilities.caption", {
    shown: shown.ops,
    total,
    groups: laterCountMessage(shown.groups.length, {
      one: "capabilities.groups.one",
      many: "capabilities.groups.many",
    }),
  });
  return (
    <div className="paper-capability-page">
      <header className="paper-capability-bar">
        <Button variant="ghost" icon="back" onPress={onBack}>
          {backLabel}
        </Button>
      </header>
      <main className="paper-capability-content" aria-labelledby={headingId}>
        <h1 id={headingId} className="paper-capability-heading">
          {laterMessage("capabilities.title")}
        </h1>
        <p className="paper-capability-lede">{laterMessage("capabilities.lede")}</p>
        <dl className="paper-capability-legend">
          {(["round-trip", "write", "read", "unsupported"] as const).map((status) => (
            <div key={status}>
              <dt>
                <StatusBadge status={status} />
              </dt>
              <dd>{laterMessage(STATUS_MEANS[status])}</dd>
            </div>
          ))}
        </dl>
        <Filters matrix={matrix} filter={filter} onChange={setFilter} />
        {shown.ops === 0 ? (
          <EmptyState
            title={laterMessage("capabilities.empty", { query: filter.query.trim() })}
            actions={<Button onPress={() => setFilter(NO_FILTER)}>{laterMessage("capabilities.clear")}</Button>}
          />
        ) : (
          <MatrixTable
            groups={shown.groups}
            surfaces={SURFACES.filter((s) => filter.surfaces.includes(s))}
            caption={caption}
          />
        )}
        <p className="paper-capability-provenance">
          {laterMessage("capabilities.provenance", { version })}{" "}
          <Button variant="ghost" size={26} onPress={onHowTested}>
            {laterMessage("capabilities.howTested")}
          </Button>
        </p>
      </main>
    </div>
  );
}
