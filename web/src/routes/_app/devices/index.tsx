import { useQuery } from "@tanstack/react-query";
import { createFileRoute } from "@tanstack/react-router";
import { LayoutGrid, List, Search } from "lucide-react";
import { useState } from "react";
import type { Device, Live, Overview } from "../../../api/types";
import { overviewQuery, statusQuery } from "../../../backend/queries";
import { DeviceCard, HubCard } from "../../../components/device-card";
import { DeviceList } from "../../../components/device-list";
import { PageHeader } from "../../../components/layout";
import { LoadState, StatusError } from "../../../components/load-state";
import { PairDialog } from "../../../components/pair-dialog";
import { UpdateAll } from "../../../components/update-all";
import { WaitingDevices } from "../../../components/waiting-devices";
import { type DeviceState, deviceState, sortDevices } from "../../../lib/device-state";
import { type DeviceView, loadDeviceView, saveDeviceView } from "../../../lib/device-view";
import { type DeviceFilter, filterDevices } from "../../../lib/devices";
import { nowSeconds } from "../../../lib/format";
import { cn } from "../../../lib/utils";
import { m } from "../../../paraglide/messages.js";

export const Route = createFileRoute("/_app/devices/")({ component: Devices });

const segment = (active: boolean) =>
  cn(
    "flex h-8 cursor-pointer items-center gap-1.5 rounded-md px-3 text-sm pointer-coarse:h-10 [&_svg]:size-4",
    active ? "bg-background font-medium shadow-sm" : "text-muted-strong",
  );

function Devices() {
  const { data: overview, error } = useQuery(overviewQuery);
  const { data: live, error: liveError } = useQuery(statusQuery);
  const [search, setSearch] = useState("");
  const [filter, setFilter] = useState<DeviceFilter>("all");
  const [view, setView] = useState<DeviceView>(() => loadDeviceView(localStorage));
  const choose = (next: DeviceView) => {
    setView(next);
    saveDeviceView(localStorage, next);
  };
  const counts = {
    all: overview?.devices.length ?? 0,
    online: overview?.devices.filter((d) => d.online).length ?? 0,
    offline: overview?.devices.filter((d) => !d.online).length ?? 0,
  };
  const now = nowSeconds();
  const states = new Map(
    overview
      ? overview.devices.map((d) => [d.id, deviceState(overview, live, d, now)] as const)
      : [],
  );
  const devices = overview
    ? sortDevices(
        filterDevices(overview.devices, filter, search),
        (d) => states.get(d.id)?.rank ?? 2,
      )
    : [];

  return (
    <>
      <PageHeader
        title={m.devices_title()}
        description={m.devices_description()}
        actions={
          <>
            {overview && <UpdateAll overview={overview} live={live} />}
            <PairDialog variant="default" />
          </>
        }
      />
      {overview ? (
        <Toolbar
          search={search}
          onSearch={setSearch}
          filter={filter}
          onFilter={setFilter}
          counts={counts}
          view={view}
          onView={choose}
        />
      ) : (
        <LoadState error={error} />
      )}
      {overview && <StatusError live={live} error={liveError} />}
      <WaitingDevices waiting={live?.waiting ?? []} phones={live?.pending ?? []} />
      {overview &&
        (view === "cards" ? (
          <DeviceCards
            overview={overview}
            live={live}
            devices={devices}
            states={states}
            now={now}
          />
        ) : (
          <DeviceList overview={overview} live={live} devices={devices} states={states} now={now} />
        ))}
    </>
  );
}

/** Search, the online filter and the choice between cards and list. */
function Toolbar({
  search,
  onSearch,
  filter,
  onFilter,
  counts,
  view,
  onView,
}: {
  search: string;
  onSearch: (search: string) => void;
  filter: DeviceFilter;
  onFilter: (filter: DeviceFilter) => void;
  counts: Record<DeviceFilter, number>;
  view: DeviceView;
  onView: (view: DeviceView) => void;
}) {
  return (
    <div className="flex flex-wrap items-center gap-3">
      <label className="relative flex min-w-[200px] flex-1 items-center">
        <span className="sr-only">{m.devices_search()}</span>
        <Search
          className="pointer-events-none absolute left-3 size-4 text-muted-foreground"
          aria-hidden="true"
        />
        <input
          type="search"
          placeholder={m.devices_search()}
          value={search}
          onChange={(e) => onSearch(e.target.value)}
          className="h-9 w-full rounded-md border border-border bg-background pr-3 pl-9 pointer-coarse:h-11 pointer-coarse:text-base"
        />
      </label>
      <fieldset className="flex gap-1 rounded-lg bg-muted p-1">
        <legend className="sr-only">{m.devices_filter()}</legend>
        {(["all", "online", "offline"] as const).map((f) => (
          <button
            key={f}
            type="button"
            aria-pressed={filter === f}
            onClick={() => onFilter(f)}
            className={segment(filter === f)}
          >
            {{
              all: m.devices_filter_all,
              online: m.devices_filter_online,
              offline: m.devices_filter_offline,
            }[f]({ count: counts[f] })}
          </button>
        ))}
      </fieldset>
      <fieldset className="ml-auto flex gap-1 rounded-lg bg-muted p-1">
        <legend className="sr-only">{m.devices_view()}</legend>
        {(["cards", "list"] as const).map((v) => (
          <button
            key={v}
            type="button"
            aria-pressed={view === v}
            onClick={() => onView(v)}
            className={segment(view === v)}
          >
            {v === "cards" ? <LayoutGrid aria-hidden="true" /> : <List aria-hidden="true" />}
            {v === "cards" ? m.devices_view_cards() : m.devices_view_list()}
          </button>
        ))}
      </fieldset>
    </div>
  );
}

/** The card's six rows are rows of this grid, so the lines of neighbours are level. */
const CARD_CELL = "row-span-6 mb-4 grid grid-rows-subgrid";

/** The devices as cards: one column on a phone, two on a tablet, three on a desktop. */
function DeviceCards({
  overview,
  live,
  devices,
  states,
  now,
}: {
  overview: Overview;
  live: Live | undefined;
  devices: readonly Device[];
  states: ReadonlyMap<string, DeviceState>;
  now: number;
}) {
  return (
    <ul
      aria-label={m.devices_list()}
      className="grid grid-cols-[repeat(auto-fill,minmax(min(100%,320px),1fr))] gap-x-4"
    >
      {devices.map((device) => {
        const state = states.get(device.id);
        return (
          state && (
            <li key={device.id} className={CARD_CELL}>
              <DeviceCard overview={overview} live={live} device={device} state={state} now={now} />
            </li>
          )
        );
      })}
      <li className={CARD_CELL}>
        <HubCard overview={overview} />
      </li>
    </ul>
  );
}
