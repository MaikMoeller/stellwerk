import { useQuery, useQueryClient } from "@tanstack/react-query";
import { Link, useNavigate } from "@tanstack/react-router";
import { FlaskConical, Folder, KeyRound, LayoutGrid, Monitor, TriangleAlert } from "lucide-react";
import type { ReactNode } from "react";
import { api } from "../backend";
import type { LinkState } from "../backend/live";
import { overviewQuery, sessionQuery } from "../backend/queries";
import { forgetDrafts } from "../lib/draft-store";
import { cn } from "../lib/utils";
import { m } from "../paraglide/messages.js";
import { Switches } from "./app-switches";

// What the sidebar holds: beside the content on a wide screen, in the menu on a phone. Built like
// the sidebars of Spielstand, Haul and Namarr.

const navLink =
  "flex h-10 items-center gap-3 rounded-lg px-3 text-sm font-medium text-muted-foreground hover:bg-hover hover:text-strong pointer-coarse:h-11 [&_svg]:size-4 [&_svg]:shrink-0";
const navActive = "bg-active text-strong";

const INSTALLATION_URL = "https://speicherstadt.org/stellwerk/installation.html";
const RELEASES_URL = "https://github.com/Speicherstadt/stellwerk/releases";
export const IS_DEMO_SITE = import.meta.env.VITE_DEMO_SITE === "1";

function hostOf(address: string): string {
  return address.replace(/^\w+:\/\//, "").replace(/:\d+$/, "");
}

/** The number of open conflicts in the warning colours, nothing without any. */
export function ConflictCount({ count, className }: { count: number; className?: string }) {
  if (count === 0) return null;
  return (
    <span
      className={cn(
        "rounded-full border border-warn-border bg-warn px-1.5 text-xs leading-[18px] font-semibold text-warn-foreground tabular-nums",
        className,
      )}
    >
      {count}
    </span>
  );
}

/** The column at the end of a link: every count centred in the same width. */
function CountColumn({ children }: { children: ReactNode }) {
  return <span className="ml-auto flex w-9 shrink-0 justify-center tabular-nums">{children}</span>;
}

/** A count that only informs: folders, devices. */
function Count({ children }: { children: ReactNode }) {
  return (
    <CountColumn>
      <span className="font-mono text-xs text-dim">{children}</span>
    </CountColumn>
  );
}

/** The pages; `onNavigate` closes the menu on a phone. */
export function MainNav({ conflicts, onNavigate }: { conflicts: number; onNavigate?: () => void }) {
  const { data: overview } = useQuery(overviewQuery);
  const link = { className: navLink, activeProps: { className: navActive }, onClick: onNavigate };
  return (
    <nav aria-label={m.nav_label()} className="flex flex-col gap-0.5">
      <Link to="/" {...link} activeOptions={{ exact: true }}>
        <LayoutGrid aria-hidden="true" />
        {m.nav_overview()}
      </Link>
      <Link to="/folders" {...link}>
        <Folder aria-hidden="true" />
        {m.nav_folders()}
        <Count>{overview?.folders.length}</Count>
      </Link>
      <Link to="/devices" {...link}>
        <Monitor aria-hidden="true" />
        {m.nav_devices()}
        <Count>{overview?.devices.length}</Count>
      </Link>
      <Link to="/conflicts" {...link}>
        <TriangleAlert aria-hidden="true" />
        {m.nav_conflicts()}
        <CountColumn>
          <ConflictCount count={conflicts} />
        </CountColumn>
      </Link>
      <Link to="/tokens" {...link}>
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
      className="flex flex-col gap-1 rounded-[10px] border border-line-2 bg-card p-3 text-xs text-muted-foreground"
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
        className="text-link underline hover:text-link-hover"
      >
        {m.demo_notice_install()}
      </a>
    </section>
  );
}

export const linkDot = (link: LinkState) =>
  ({
    open: "bg-ok",
    closed: "bg-danger",
    connecting: "bg-offline",
    outdated: "bg-warn-foreground",
  })[link];

export const linkText = (link: LinkState) =>
  ({
    open: m.server_online,
    closed: m.server_offline,
    connecting: m.server_connecting,
    outdated: m.server_outdated,
  })[link]();

/** Whether the server is reachable, where it is, which revision and version, and logging out. */
function StatusBox({ link }: { link: LinkState }) {
  const { data: overview } = useQuery(overviewQuery);
  const queryClient = useQueryClient();
  const navigate = useNavigate();
  // Out in any case: a failed logout (session already gone, server down) must not keep the
  // admin on a page that no longer works.
  const logout = async () => {
    try {
      await api.logout();
    } finally {
      forgetDrafts(sessionStorage);
      queryClient.removeQueries({ queryKey: sessionQuery.queryKey });
      await navigate({ to: "/login" });
    }
  };
  return (
    <div className="flex flex-col gap-1.5 rounded-[10px] border border-line-2 bg-card p-4">
      <span className="flex items-center gap-2 text-[13px] font-medium text-strong" role="status">
        <span className={cn("size-2 shrink-0 rounded-full", linkDot(link))} />
        {linkText(link)}
      </span>
      <span className="text-xs text-muted-foreground">
        {m.server_revision({ revision: overview?.revision ?? "…" })}
      </span>
      {overview && (
        <span className="truncate font-mono text-xs text-dim">{hostOf(overview.hub.address)}</span>
      )}
      {overview && (
        <a
          href={`${RELEASES_URL}/tag/v${overview.version}`}
          target="_blank"
          rel="noreferrer"
          title={m.nav_release_notes()}
          className="inline-flex min-h-6 items-center self-start font-mono text-xs text-dim hover:text-strong pointer-coarse:min-h-11"
        >
          {m.app_version({ version: overview.version })}
        </a>
      )}
      {!IS_DEMO_SITE && (
        <button
          type="button"
          onClick={logout}
          className="inline-flex min-h-6 cursor-pointer items-center self-start text-xs text-link hover:text-link-hover pointer-coarse:min-h-11"
        >
          {m.logout()}
        </button>
      )}
    </div>
  );
}

/** Under the pages: the demo's note, language and colour scheme, then the status box. */
export function SidebarFooter({ link }: { link: LinkState }) {
  return (
    <div className="mt-auto flex flex-col gap-3">
      {IS_DEMO_SITE && <DemoNotice />}
      <Switches />
      <StatusBox link={link} />
    </div>
  );
}
