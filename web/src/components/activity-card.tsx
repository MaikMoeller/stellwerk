import { useQuery } from "@tanstack/react-query";
import { Link } from "@tanstack/react-router";
import { useState } from "react";
import type { Overview } from "../api/types";
import { EVENT_STEPS, eventsQuery, moreEventsQuery } from "../backend/queries";
import { type DayGroup, groupByDay } from "../lib/activity";
import { errorMessage } from "../lib/errors";
import { clockTime, dayName, describeEvent } from "../lib/format";
import { cn } from "../lib/utils";
import { m } from "../paraglide/messages.js";
import { Card } from "./ui/card";

function dayLabel(group: DayGroup<{ at: number }>): string {
  if (group.daysAgo === 0) return m.activity_today();
  if (group.daysAgo === 1) return m.activity_yesterday();
  return dayName(group.items[0]?.item.at ?? 0);
}

/** The latest events under one heading per day; a time stands only where it changes. */
export function ActivityCard({ overview }: { overview: Overview }) {
  const [step, setStep] = useState(0);
  const first = useQuery(eventsQuery).data;
  const limit = EVENT_STEPS[step] ?? EVENT_STEPS[0];
  const more = useQuery({ ...moreEventsQuery(limit), enabled: step > 0 });
  // What the step before had loaded stays when the next one fails.
  const before = useQuery({
    ...moreEventsQuery(EVENT_STEPS[step - 1] ?? EVENT_STEPS[0]),
    enabled: false,
  }).data;
  const events = step > 0 ? (more.data ?? before ?? first) : first;
  // Until the longer list is there, the button stays, and with it the keyboard focus.
  const loaded = step === 0 || (more.data !== undefined && !more.isPlaceholderData);
  const hasMore = loaded
    ? (events?.length ?? 0) >= limit && step < EVENT_STEPS.length - 1
    : more.isLoading || more.isError || more.isPlaceholderData;
  const showMore = () => {
    if (loaded) setStep(step + 1);
    else if (more.isError) more.refetch();
  };
  const keepsVersions = (folderId: string) =>
    overview.folders.some((f) => f.id === folderId && f.versioning.type !== "none");
  return (
    <Card aria-labelledby="activity-title" className="flex flex-col gap-3 px-5 py-4">
      <h2 id="activity-title" className="text-base font-semibold">
        {m.activity_title()}
      </h2>
      {events?.length === 0 && <p className="text-muted-foreground">{m.activity_nothing()}</p>}
      {groupByDay(events ?? [], new Date()).map((group) => (
        <section key={group.day} aria-labelledby={`day-${group.day}`} className="flex flex-col">
          <h3 id={`day-${group.day}`} className="pb-1 text-xs font-medium text-muted-foreground">
            {dayLabel(group)}
          </h3>
          <ol className="flex flex-col">
            {group.items.map(({ item: event, showTime }) => (
              <li
                key={event.id}
                className="flex gap-3 border-t border-border/60 py-1.5 text-[13px] first:border-0"
              >
                <time
                  dateTime={new Date(event.at * 1000).toISOString()}
                  className={cn(
                    "w-11 shrink-0 font-mono text-xs text-muted-foreground tabular-nums",
                    !showTime && "invisible",
                  )}
                >
                  {clockTime(event.at)}
                </time>
                <span className="min-w-0">
                  {describeEvent(event, overview.devices, overview.folders)}
                  {event.kind === "deletions" &&
                    event.folderId &&
                    keepsVersions(event.folderId) && (
                      <>
                        {" "}
                        <Link
                          to="/folders/$folderId"
                          params={{ folderId: event.folderId }}
                          search={{ tab: "versions" }}
                          className="inline-flex items-center font-medium whitespace-nowrap underline underline-offset-2 pointer-coarse:min-h-11"
                        >
                          {m.event_deletions_restore()}
                        </Link>
                      </>
                    )}
                </span>
              </li>
            ))}
          </ol>
        </section>
      ))}
      {more.error && !loaded && (
        <p role="alert" className="text-[13px] text-danger">
          {errorMessage(more.error)}
        </p>
      )}
      {hasMore && (
        <button
          type="button"
          onClick={showMore}
          className="min-h-9 cursor-pointer self-start text-xs font-medium underline underline-offset-2 pointer-coarse:min-h-11"
        >
          {m.activity_more()}
        </button>
      )}
    </Card>
  );
}
