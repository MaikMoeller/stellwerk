import { useQuery } from "@tanstack/react-query";
import { Menu, X } from "lucide-react";
import { Dialog } from "radix-ui";
import { type ReactNode, useState } from "react";
import { type LinkState, useLiveUpdates } from "../backend/live";
import { statusQuery } from "../backend/queries";
import { cn } from "../lib/utils";
import { m } from "../paraglide/messages.js";
import { Brand } from "./brand";
import { PageTitle } from "./page-title";
import { ConflictCount, linkDot, linkText, MainNav, SidebarFooter } from "./sidebar";

export function Layout({ children }: { children: ReactNode }) {
  const { data: live } = useQuery(statusQuery);
  const conflicts = Object.values(live?.conflicts ?? {}).reduce(
    (sum, list) => sum + list.length,
    0,
  );
  const link = useLiveUpdates();

  return (
    <div className="flex min-h-dvh flex-col roomy:flex-row">
      <a
        href="#main"
        className="sr-only z-50 rounded-lg bg-primary px-4 py-2 font-semibold text-primary-foreground focus:not-sr-only focus:fixed focus:top-2 focus:left-2"
      >
        {m.skip_to_content()}
      </a>
      {/* The column keeps the sidebar's colour down the whole page; its content stays put at screen
          height, so it does not jump with the page length when switching pages. */}
      <aside className="hidden w-[232px] shrink-0 border-r border-line-2 bg-sidebar roomy:block">
        <div className="sticky top-0 flex h-dvh flex-col gap-7 overflow-y-auto px-4 py-6">
          <div className="px-2">
            <Brand />
          </div>
          <MainNav conflicts={conflicts} />
          <SidebarFooter link={link} />
        </div>
      </aside>
      <MobileBar conflicts={conflicts} link={link} />
      <main
        id="main"
        tabIndex={-1}
        className="min-w-0 flex-1 px-4 pt-6 pb-12 outline-none sm:px-10 roomy:pt-7"
      >
        <div className="mx-auto flex max-w-[1200px] flex-col gap-6">{children}</div>
      </main>
    </div>
  );
}

/**
 * On a phone, upright or sideways: a slim bar on top with the menu, so every page starts with
 * its content. The menu holds the same as the sidebar and closes when a page is picked.
 */
function MobileBar({ conflicts, link }: { conflicts: number; link: LinkState }) {
  const [open, setOpen] = useState(false);
  return (
    <header className="sticky top-0 z-30 flex h-14 items-center gap-2 border-b border-line-2 bg-sidebar px-2 roomy:hidden">
      <Dialog.Root open={open} onOpenChange={setOpen}>
        <Dialog.Trigger
          className="relative grid size-11 shrink-0 cursor-pointer place-items-center rounded-lg hover:bg-hover"
          aria-label={conflicts > 0 ? m.nav_open_conflicts({ count: conflicts }) : m.nav_open()}
        >
          <Menu className="size-5" aria-hidden="true" />
          <ConflictCount count={conflicts} className="absolute top-0.5 right-0" />
        </Dialog.Trigger>
        <Dialog.Portal>
          <Dialog.Overlay className="fixed inset-0 z-40 bg-backdrop" />
          <Dialog.Content
            aria-describedby={undefined}
            className="fixed inset-y-0 left-0 z-50 flex w-[min(300px,85vw)] flex-col gap-5 overflow-y-auto border-r border-line-2 bg-sidebar px-4 py-2 pb-6 shadow-xl"
          >
            <div className="flex items-center justify-between gap-2 pl-2">
              <Brand />
              <Dialog.Close
                className="grid size-11 shrink-0 cursor-pointer place-items-center rounded-lg hover:bg-hover"
                aria-label={m.nav_close()}
              >
                <X className="size-5" aria-hidden="true" />
              </Dialog.Close>
            </div>
            <Dialog.Title className="sr-only">{m.nav_menu()}</Dialog.Title>
            <MainNav conflicts={conflicts} onNavigate={() => setOpen(false)} />
            <SidebarFooter link={link} />
          </Dialog.Content>
        </Dialog.Portal>
      </Dialog.Root>
      <Brand />
      <span className="ml-auto flex items-center gap-2 pr-2 text-xs text-muted-foreground">
        <span className={cn("size-2 shrink-0 rounded-full", linkDot(link))} />
        <span className="max-[380px]:sr-only">{linkText(link)}</span>
      </span>
    </header>
  );
}

export function PageHeader({
  title,
  description,
  actions,
}: {
  title: string;
  description?: ReactNode;
  actions?: ReactNode;
}) {
  return (
    <div className="flex flex-wrap items-end justify-between gap-4">
      <PageTitle title={title} />
      <div className="flex flex-col gap-1">
        <h1 className="text-2xl font-semibold tracking-tight">{title}</h1>
        {description && <p className="text-muted-foreground">{description}</p>}
      </div>
      {actions && <div className="flex flex-wrap gap-2">{actions}</div>}
    </div>
  );
}
