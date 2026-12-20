/** Events grouped by day; within a day an event shows its time only when it differs from the one
 * above, so a burst of events in the same minute carries one time, not eight. */

export type Dated = { at: number };

export type DayGroup<T extends Dated> = {
  /** `YYYY-MM-DD` in local time. */
  day: string;
  /** 0 today, 1 yesterday, … */
  daysAgo: number;
  items: { item: T; showTime: boolean }[];
};

const pad = (n: number) => String(n).padStart(2, "0");

function localDay(d: Date): string {
  return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}`;
}

/** Whole calendar days between two local days, the same across a change to summer time. */
function daysBetween(day: string, today: string): number {
  const utc = (s: string) => {
    const [y, mo, d] = s.split("-").map(Number);
    return Date.UTC(y ?? 0, (mo ?? 1) - 1, d ?? 1);
  };
  return Math.round((utc(today) - utc(day)) / 86_400_000);
}

/** Groups items (newest first, `at` in seconds) by local day. */
export function groupByDay<T extends Dated>(items: readonly T[], now: Date): DayGroup<T>[] {
  const today = localDay(now);
  const dated = items.map((item) => {
    const at = new Date(item.at * 1000);
    return { item, day: localDay(at), minute: `${at.getHours()}:${at.getMinutes()}` };
  });
  const days = [...new Set(dated.map((d) => d.day))];
  return days.map((day) => ({
    day,
    daysAgo: daysBetween(day, today),
    items: dated
      .filter((d) => d.day === day)
      .map((d, i, all) => ({ item: d.item, showTime: i === 0 || all[i - 1]?.minute !== d.minute })),
  }));
}
