import { useQuery } from "@tanstack/react-query";
import { createFileRoute, Link } from "@tanstack/react-router";
import { overviewQuery, statusQuery } from "../../../backend/queries";
import { LoadState } from "../../../components/load-state";
import { PageTitle } from "../../../components/page-title";
import { SyncFiles } from "../../../components/sync-files/sync-files";
import { m } from "../../../paraglide/messages.js";

/** Die Dateien eines Ordners, die auf einem Gerät nicht synchron sind. */
export const Route = createFileRoute("/_app/folders/$folderId_/devices/$deviceId")({
  component: SyncFilesPage,
});

function SyncFilesPage() {
  const { folderId, deviceId } = Route.useParams();
  const { data: overview, error } = useQuery(overviewQuery);
  const { data: live } = useQuery(statusQuery);
  if (!overview) return <LoadState error={error} />;
  const folder = overview.folders.find((f) => f.id === folderId);
  const device = overview.devices.find((d) => d.id === deviceId);
  if (!folder || !device) {
    return (
      <p className="text-muted-foreground">
        {folder ? m.device_gone() : m.folder_gone()}{" "}
        <Link to="/folders" className="underline">
          {m.folder_back()}
        </Link>
      </p>
    );
  }
  return (
    <>
      <PageTitle title={`${folder.label} · ${device.name}`} />
      <SyncFiles
        key={`${folderId}/${deviceId}`}
        folder={folder}
        device={device}
        devices={overview.devices}
        live={live}
      />
    </>
  );
}
