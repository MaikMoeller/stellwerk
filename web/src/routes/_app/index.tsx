import { useQuery } from "@tanstack/react-query";
import { createFileRoute } from "@tanstack/react-router";
import { Fragment, useState } from "react";
import type { Overview as OverviewData } from "../../api/types";
import { overviewQuery, statusQuery } from "../../backend/queries";
import { ActivityCard } from "../../components/activity-card";
import { PageHeader } from "../../components/layout";
import { StatusError } from "../../components/load-state";
import { Matrix } from "../../components/matrix";
import { NeedsCard } from "../../components/needs-card";
import { NewFolderDialog } from "../../components/new-folder-dialog";
import { PairDialog } from "../../components/pair-dialog";
import { isSetUp, StartCard } from "../../components/start-card";
import { ErrorNote } from "../../components/ui/feedback";
import { useLive } from "../../components/use-live";
import { nowSeconds } from "../../lib/format";
import { needs } from "../../lib/needs";
import { hubReports } from "../../lib/progress";
import { statusParts } from "../../lib/status-line";
import { m } from "../../paraglide/messages.js";

export const Route = createFileRoute("/_app/")({ component: Overview });

function Overview() {
  const { data: overview, error } = useQuery(overviewQuery);
  const pairing = useState(false);
  const newFolder = useState(false);
  return (
    <>
      <PageHeader
        title={m.overview_title()}
        description={overview ? <StatusLine overview={overview} /> : "…"}
        actions={
          <>
            <PairDialog state={pairing} />
            <NewFolderDialog state={newFolder} />
          </>
        }
      />
      <ErrorNote error={error} />
      {overview && (
        <>
          <LoadError />
          {!isSetUp(overview) && (
            <StartCard
              overview={overview}
              onPair={() => pairing[1](true)}
              onNewFolder={() => newFolder[1](true)}
            />
          )}
          <Attention overview={overview} />
          <Matrix overview={overview} />
          <ActivityCard overview={overview} />
        </>
      )}
    </>
  );
}

// The parts that need the live state read it themselves: an update draws only them again, not the
// matrix with them.

function StatusLine({ overview }: { overview: OverviewData }) {
  const parts = useLive((live) => statusParts(overview, live, nowSeconds()));
  return (
    <span className="flex flex-wrap gap-x-2">
      {parts.map((part, i) => (
        <Fragment key={part}>
          {i > 0 && <span aria-hidden="true">·</span>}
          <span className="whitespace-nowrap">{part}</span>
        </Fragment>
      ))}
    </span>
  );
}

function LoadError() {
  const { data: live, error } = useQuery(statusQuery);
  return <StatusError live={live} error={error} />;
}

/**
 * What needs the person; on a new server without „nothing to do“, as the way in is above, and also
 * without it as long as nobody knows.
 */
function Attention({ overview }: { overview: OverviewData }) {
  const open = useLive((live) => needs(overview, live));
  const known = useLive((live) => live !== undefined && hubReports(live));
  return (
    (open.length > 0 || (known && isSetUp(overview))) && (
      <NeedsCard needs={open} zentrale={overview.version} />
    )
  );
}
