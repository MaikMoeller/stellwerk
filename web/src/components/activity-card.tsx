import { useQuery } from "@tanstack/react-query";
import type { Overview } from "../api/types";
import { eventsQuery } from "../backend/queries";
import { type DayGroup, groupByDay } from "../lib/activity";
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
  const { data: events } = useQuery(eventsQuery);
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
                </span>
              </li>
            ))}
          </ol>
        </section>
      ))}
    </Card>
  );
}
