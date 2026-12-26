import type { z } from "zod";
import {
  type Api,
  ApiError,
  apiTokenSchema,
  conflictContentSchema,
  createdTokenSchema,
  deviceSchema,
  directorySchema,
  enrollmentSchema,
  enrollmentStatusSchema,
  eventSchema,
  fileVersionsSchema,
  folderSchema,
  leftoversSchema,
  liveSchema,
  overviewSchema,
  protonPrefixesSchema,
  removedSchema,
  revertedSchema,
  revisionSchema,
  type Session,
  sessionSchema,
  type VersionRef,
  versionContentSchema,
  whySchema,
} from "./types";

/**
 * The body as JSON, or `undefined` when it is not JSON: a proxy's HTML error page, a plain-text
 * 404. The status decides what happened, not whether the body parses.
 */
function parseJson(text: string): unknown {
  if (!text) return null;
  try {
    return JSON.parse(text);
  } catch {
    return undefined;
  }
}

/** The Zentrale's `{"error": "…"}`, if that is what came back. */
function errorText(json: unknown): string | undefined {
  return json && typeof json === "object" && "error" in json && typeof json.error === "string"
    ? json.error
    : undefined;
}

type Request = (method: string, path: string, body?: unknown) => Promise<unknown>;

const parsed =
  <T>(schema: z.ZodType<T>) =>
  (json: unknown): T =>
    schema.parse(json);

/** A folder on one device. */
const shareUrl = (folderId: string, deviceId: string) =>
  `/api/folders/${encodeURIComponent(folderId)}/devices/${encodeURIComponent(deviceId)}`;

const versionsUrl = (folderId: string) => `/api/folders/${encodeURIComponent(folderId)}/versions`;
const versionQuery = ({ path, versionTime }: VersionRef) =>
  new URLSearchParams({ path, versionTime }).toString();

/** Konflikte, Versionen, Prefixe und warum ein Gerät nicht bei 100 % ist: Dateien in einem Ordner. */
const folderFilesApi = (
  request: Request,
): Pick<
  Api,
  | "conflictContent"
  | "resolveConflict"
  | "versions"
  | "protonPrefixes"
  | "restoreVersions"
  | "versionContent"
  | "versionFileUrl"
  | "why"
  | "revert"
> => ({
  conflictContent: (folderId, path) =>
    request(
      "GET",
      `/api/folders/${encodeURIComponent(folderId)}/conflicts/content?path=${encodeURIComponent(path)}`,
    ).then(parsed(conflictContentSchema)),
  resolveConflict: async (folderId, path, keep) => {
    await request("POST", `/api/folders/${encodeURIComponent(folderId)}/conflicts/resolve`, {
      path,
      keep,
    });
  },
  versions: (folderId) =>
    request("GET", `/api/folders/${encodeURIComponent(folderId)}/versions`).then(
      parsed(fileVersionsSchema.array()),
    ),
  protonPrefixes: (folderId) =>
    request("GET", `/api/folders/${encodeURIComponent(folderId)}/proton-prefixes`).then(
      parsed(protonPrefixesSchema),
    ),
  restoreVersions: async (folderId, versions) => {
    await request("POST", `${versionsUrl(folderId)}/restore`, { versions });
  },
  versionContent: (folderId, version) =>
    request("GET", `${versionsUrl(folderId)}/content?${versionQuery(version)}`).then(
      parsed(versionContentSchema),
    ),
  versionFileUrl: (folderId, version) => `${versionsUrl(folderId)}/file?${versionQuery(version)}`,
  why: (folderId, deviceId, limit) =>
    request("GET", `${shareUrl(folderId, deviceId)}/why?limit=${limit}`).then(parsed(whySchema)),
  revert: (folderId, deviceId) =>
    request("POST", `${shareUrl(folderId, deviceId)}/revert`)
      .then(parsed(revertedSchema))
      .then((reverted) => reverted.backups),
});

/**
 * By how many seconds the browser's clock is ahead of the server's, from an answer's `Date`; 0
 * without one, and for the second or so that only the rounding and the way here make.
 */
function clockAhead(date: string | null): number {
  const ahead = date ? Math.round((Date.now() - Date.parse(date)) / 1000) : 0;
  return Math.abs(ahead) > 2 ? ahead : 0;
}

/** The real Zentrale. Remembers the CSRF token from the session for every change. */
export function httpApi(): Api {
  let csrfToken: string | undefined;

  const send = async (method: string, path: string, body?: unknown) => {
    const headers: Record<string, string> = {};
    if (body !== undefined) headers["Content-Type"] = "application/json";
    if (method !== "GET" && csrfToken) headers["X-CSRF-Token"] = csrfToken;
    const response = await fetch(path, {
      method,
      headers,
      credentials: "same-origin",
      body: body === undefined ? undefined : JSON.stringify(body),
    });
    const json = parseJson(await response.text());
    if (!response.ok) throw new ApiError(response.status, errorText(json) ?? response.statusText);
    return { json, clockAhead: clockAhead(response.headers.get("Date")) };
  };
  const request: Request = async (method, path, body) => (await send(method, path, body)).json;

  const remember = (session: Session): Session => {
    csrfToken = session.csrfToken;
    return session;
  };

  return {
    session: () => request("GET", "/api/session").then(parsed(sessionSchema)).then(remember),
    login: (password) =>
      request("POST", "/api/login", { password }).then(parsed(sessionSchema)).then(remember),
    logout: async () => {
      await request("POST", "/api/logout");
      csrfToken = undefined;
    },
    overview: () => request("GET", "/api/overview").then(parsed(overviewSchema)),
    createFolder: (label) => request("POST", "/api/folders", { label }).then(parsed(folderSchema)),
    updateFolder: async (id, patch) => {
      await request("PATCH", `/api/folders/${encodeURIComponent(id)}`, patch);
    },
    deleteFolder: async (id, deleteHubCopy) => {
      const url = `/api/folders/${encodeURIComponent(id)}`;
      if (deleteHubCopy) {
        return removedSchema.parse(await request("DELETE", `${url}?hubCopy=delete`));
      }
      await request("DELETE", url);
      return { hubCopyDeleted: false };
    },
    leftovers: () => request("GET", "/api/leftovers").then(parsed(leftoversSchema)),
    deleteLeftover: async (name) => {
      await request("DELETE", `/api/leftovers/${encodeURIComponent(name)}`);
    },
    applyShares: (changes) =>
      request("POST", "/api/shares", { changes }).then(parsed(revisionSchema)),
    updateDevice: (id, patch) =>
      request("PATCH", `/api/devices/${encodeURIComponent(id)}`, patch).then(parsed(deviceSchema)),
    deleteDevice: async (id) => {
      await request("DELETE", `/api/devices/${encodeURIComponent(id)}`);
    },
    updateAgent: async (id) => {
      await request("POST", `/api/devices/${encodeURIComponent(id)}/update`);
    },
    browse: (deviceId, path) =>
      request(
        "GET",
        `/api/devices/${encodeURIComponent(deviceId)}/browse?path=${encodeURIComponent(path)}`,
      ).then(parsed(directorySchema)),
    createEnrollment: async () => {
      const { json, clockAhead } = await send("POST", "/api/enrollments");
      const enrollment = enrollmentSchema.parse(json);
      // By the browser's clock, which the page counts down with.
      return { ...enrollment, expiresAt: enrollment.expiresAt + clockAhead };
    },
    enrollmentStatus: (code) =>
      request("POST", "/api/enrollments/status", { code }).then(parsed(enrollmentStatusSchema)),
    approveWaiting: async (fingerprint) => {
      await request("POST", `/api/waiting/${encodeURIComponent(fingerprint)}/approve`);
    },
    rejectWaiting: async (fingerprint) => {
      await request("POST", `/api/waiting/${encodeURIComponent(fingerprint)}/reject`);
    },
    addPhone: (syncthingId, name) =>
      request("POST", "/api/phones", { syncthingId, name }).then(parsed(deviceSchema)),
    dismissPhone: async (syncthingId) => {
      await request("DELETE", `/api/phones/pending/${encodeURIComponent(syncthingId)}`);
    },
    status: () => request("GET", "/api/status").then(parsed(liveSchema)),
    ...folderFilesApi(request),
    events: (limit = 20) =>
      request("GET", `/api/events?limit=${limit}`).then(parsed(eventSchema.array())),
    tokens: () => request("GET", "/api/tokens").then(parsed(apiTokenSchema.array())),
    createToken: (name, scope) =>
      request("POST", "/api/tokens", { name, scope }).then(parsed(createdTokenSchema)),
    deleteToken: async (id) => {
      await request("DELETE", `/api/tokens/${encodeURIComponent(id)}`);
    },
  };
}
