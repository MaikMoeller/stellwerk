import { useQuery } from "@tanstack/react-query";
import { createFileRoute } from "@tanstack/react-router";
import { Fragment } from "react";
import { overviewQuery, statusQuery } from "../../backend/queries";
import { ActivityCard } from "../../components/activity-card";
import { PageHeader } from "../../components/layout";
import { Matrix } from "../../components/matrix";
import { NeedsCard } from "../../components/needs-card";
import { NewFolderDialog } from "../../components/new-folder-dialog";
import { PairDialog } from "../../components/pair-dialog";
import { errorMessage } from "../../lib/errors";
import { nowSeconds } from "../../lib/format";
import { needs } from "../../lib/needs";
import { statusParts } from "../../lib/status-line";
import { m } from "../../paraglide/messages.js";

export const Route = createFileRoute("/_app/")({ component: Overview });

function Overview() {
  const { data: overview, error } = useQuery(overviewQuery);
  const { data: live } = useQuery(statusQuery);
  return (
    <>
      <PageHeader
        title={m.overview_title()}
        description={
          overview ? (
            <span className="flex flex-wrap gap-x-2">
              {statusParts(overview, live, nowSeconds()).map((part, i) => (
                <Fragment key={part}>
                  {i > 0 && <span aria-hidden="true">·</span>}
                  <span className="whitespace-nowrap">{part}</span>
                </Fragment>
              ))}
            </span>
          ) : (
            "…"
          )
        }
        actions={
          <>
            <PairDialog />
            <NewFolderDialog />
          </>
        }
      />
      {error && <p className="text-danger">{errorMessage(error)}</p>}
      {overview && (
        <>
          <NeedsCard needs={needs(overview, live)} zentrale={overview.version} />
          <Matrix overview={overview} live={live} />
          <ActivityCard overview={overview} />
        </>
      )}
    </>
  );
}
