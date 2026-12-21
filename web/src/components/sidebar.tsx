import { useQuery, useQueryClient } from "@tanstack/react-query";
import { Link, useNavigate } from "@tanstack/react-router";
import {
  FlaskConical,
  Folder,
  KeyRound,
  Languages,
  LayoutGrid,
  LogOut,
  Monitor,
  RefreshCw,
  TriangleAlert,
} from "lucide-react";
import { api } from "../backend";
import type { LinkState } from "../backend/live";
import { overviewQuery, sessionQuery } from "../backend/queries";
import { cn } from "../lib/utils";
import { m } from "../paraglide/messages.js";
import { getLocale, type Locale, setLocale } from "../paraglide/runtime.js";
import { ThemeSwitch } from "./theme-switch";
import { Button } from "./ui/button";
import { Select } from "./ui/select";

// What the sidebar holds: beside the content on a wide screen, in the menu on a phone.

const navLink =
  "flex min-h-9 items-center gap-2.5 rounded-md px-2.5 py-2 text-muted-strong hover:bg-muted pointer-coarse:min-h-11 [&_svg]:size-4";
const navActive = "bg-muted font-medium text-foreground";

const INSTALLATION_URL = "https://speicherstadt.org/stellwerk/installation.html";
export const IS_DEMO_SITE = import.meta.env.VITE_DEMO_SITE === "1";

function hostOf(address: string): string {
  return address.replace(/^\w+:\/\//, "").replace(/:\d+$/, "");
}

/** The logo, the name and the server's host. */
export function Brand() {
  const { data: overview } = useQuery(overviewQuery);
  return (
    <div className="flex min-w-0 items-center gap-2.5">
      <div className="grid size-8 shrink-0 place-items-center rounded-lg bg-primary text-primary-foreground">
        <RefreshCw className="size-[18px]" aria-hidden="true" />
      </div>
      <div className="flex min-w-0 flex-col">
        <span className="font-semibold">Stellwerk</span>
        <span className="truncate font-mono text-xs text-muted-foreground">
          {overview ? hostOf(overview.hub.address) : "…"}
        </span>
      </div>
    </div>
  );
}

/** The amber number of open conflicts, nothing without any. */
export function ConflictCount({ count, className }: { count: number; className?: string }) {
  if (count === 0) return null;
  return (
    <span
      className={cn(
        "rounded-full bg-amber-700 px-[7px] text-xs leading-[18px] font-medium text-white",
        className,
      )}
    >
      {count}
    </span>
  );
}

/** The pages; `onNavigate` closes the menu on a phone. */
export function MainNav({ conflicts, onNavigate }: { conflicts: number; onNavigate?: () => void }) {
  const { data: overview } = useQuery(overviewQuery);
  return (
    <nav aria-label={m.nav_label()} className="flex flex-col gap-0.5">
      <Link
        to="/"
        className={navLink}
        activeProps={{ className: navActive }}
        activeOptions={{ exact: true }}
        onClick={onNavigate}
      >
        <LayoutGrid aria-hidden="true" />
        {m.nav_overview()}
      </Link>
      <Link
        to="/folders"
        className={navLink}
        activeProps={{ className: navActive }}
        onClick={onNavigate}
      >
        <Folder aria-hidden="true" />
        {m.nav_folders()}
        <span className="ml-auto text-xs text-muted-foreground">{overview?.folders.length}</span>
      </Link>
      <Link
        to="/devices"
        className={navLink}
        activeProps={{ className: navActive }}
        onClick={onNavigate}
      >
        <Monitor aria-hidden="true" />
        {m.nav_devices()}
        <span className="ml-auto text-xs text-muted-foreground">{overview?.devices.length}</span>
      </Link>
      <Link
        to="/conflicts"
        className={navLink}
        activeProps={{ className: navActive }}
        onClick={onNavigate}
      >
        <TriangleAlert aria-hidden="true" />
        {m.nav_conflicts()}
        <ConflictCount count={conflicts} className="ml-auto" />
      </Link>
      <Link
        to="/tokens"
        className={navLink}
        activeProps={{ className: navActive }}
        onClick={onNavigate}
      >
        <KeyRound aria-hidden="true" />
        {m.nav_tokens()}
      </Link>
    </nav>
  );
}

function DemoNotice() {
  return (
    <section
      aria-label={m.demo_notice_title()}
      className="flex flex-col gap-1 rounded-lg border border-border bg-background p-3 text-xs text-muted-foreground"
    >
      <span className="flex items-center gap-1.5 font-medium text-foreground">
        <FlaskConical className="size-3.5" aria-hidden="true" />
        {m.demo_notice_title()}
      </span>
      <span>{m.demo_notice_text()}</span>
      <a
        href={INSTALLATION_URL}
        target="_blank"
        rel="noreferrer"
        className="text-foreground underline"
      >
        {m.demo_notice_install()}
      </a>
    </section>
  );
}

export const linkDot = (link: LinkState) =>
  link === "open" ? "bg-ok" : link === "closed" ? "bg-danger" : "bg-offline";

export const linkText = (link: LinkState) =>
  link === "open"
    ? m.server_online()
    : link === "closed"
      ? m.server_offline()
      : m.server_connecting();

/** Server status, language, theme, logout and version, under the pages. */
export function SidebarFooter({ link }: { link: LinkState }) {
  const { data: overview } = useQuery(overviewQuery);
  const queryClient = useQueryClient();
  const navigate = useNavigate();
  // Out in any case: a failed logout (session already gone, server down) must not keep the
  // admin on a page that no longer works.
  const logout = async () => {
    try {
      await api.logout();
    } finally {
      queryClient.removeQueries({ queryKey: sessionQuery.queryKey });
      await navigate({ to: "/login" });
    }
  };
  return (
    <div className="mt-auto flex flex-col gap-3">
      {IS_DEMO_SITE && <DemoNotice />}
      <div className="flex flex-col gap-1 rounded-lg border border-border bg-background p-3">
        <div className="flex items-center gap-2 font-medium" role="status">
          <span className={cn("size-2 rounded-full", linkDot(link))} />
          {linkText(link)}
        </div>
        <span className="text-xs text-muted-foreground">
          {m.server_revision({ revision: overview?.revision ?? "…" })}
        </span>
      </div>
      <div className="flex items-center gap-2.5 px-2.5 text-sm text-muted-strong">
        <Languages className="size-4" aria-hidden="true" />
        <Select
          aria-label={m.language()}
          value={getLocale()}
          onValueChange={(locale: Locale) => setLocale(locale)}
          options={[
            { value: "de", label: "Deutsch" },
            { value: "en", label: "English" },
          ]}
          className="flex-1"
        />
      </div>
      <ThemeSwitch />
      {!IS_DEMO_SITE && (
        <Button variant="ghost" className="justify-start" onClick={logout}>
          <LogOut aria-hidden="true" />
          {m.logout()}
        </Button>
      )}
      <span className="px-2.5 text-xs text-muted-foreground">
        {m.app_version({ version: overview?.version ?? "…" })}
      </span>
    </div>
  );
}
