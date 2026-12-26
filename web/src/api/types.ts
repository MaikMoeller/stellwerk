import { z } from "zod";
import type { ConflictContent, FileVersions, VersionContent, VersionRef } from "./content-types";

export * from "./content-types";

// The Zentrale's JSON, checked at the boundary (crates/zentrale/src/api).

// Die Content-Security-Policy der Zentrale verbietet eval; ohne das probiert Zod beim ersten
// Objekt `Function("")` und löst eine Meldung in der Konsole aus (crates/zentrale/src/headers.rs).
z.config({ jitless: true });

export const modeSchema = z.enum(["sendReceive", "sendOnly", "receiveOnly"]);
export type Mode = z.infer<typeof modeSchema>;

export const deviceKindSchema = z.enum(["desktop", "laptop", "server", "phone"]);
export type DeviceKind = z.infer<typeof deviceKindSchema>;

export const deviceSchema = z.object({
  id: z.string(),
  name: z.string(),
  kind: deviceKindSchema,
  os: z.string(),
  syncthingId: z.string(),
  agentVersion: z.string(),
  syncthingVersion: z.string(),
  approved: z.boolean(),
  createdAt: z.number(),
  lastSeen: z.number().nullable(),
  appliedRev: z.number().nullable(),
  online: z.boolean(),
  onlineSince: z.number().nullable(),
  /** For a phone without an agent the start of its Syncthing ID, to compare with the app. */
  fingerprint: z.string(),
  /** False: Syncthing-Fork on Android without the Stellwerk agent; only the hub is steered. */
  managed: z.boolean().default(true),
});
export type Device = z.infer<typeof deviceSchema>;

export const versioningSchema = z.discriminatedUnion("type", [
  z.object({ type: z.literal("none") }),
  z.object({ type: z.literal("staggered"), max_age_days: z.number() }),
]);
export type Versioning = z.infer<typeof versioningSchema>;

export const folderSchema = z.object({
  id: z.string(),
  label: z.string(),
  syncthingFolderId: z.string(),
  versioning: versioningSchema,
  ignorePatterns: z.array(z.string()),
  createdAt: z.number(),
});
export type Folder = z.infer<typeof folderSchema>;

export const shareSchema = z.object({
  folderId: z.string(),
  deviceId: z.string(),
  mode: modeSchema,
  path: z.string(),
});
export type Share = z.infer<typeof shareSchema>;

export const overviewSchema = z.object({
  /** The Zentrale's release. */
  version: z.string(),
  revision: z.number(),
  hub: z.object({
    syncthingId: z.string(),
    address: z.string(),
    /** Free space where the hub keeps the folders; null where the Zentrale cannot read it. */
    freeBytes: z.number().nullable(),
    /** Whether that is so little that someone should act. */
    lowSpace: z.boolean().optional(),
  }),
  devices: z.array(deviceSchema),
  folders: z.array(folderSchema),
  shares: z.array(shareSchema),
});
export type Overview = z.infer<typeof overviewSchema>;

/** A directory on the hub that no folder uses any more, for example after a folder was removed. */
export const leftoverSchema = z.object({ name: z.string(), bytes: z.number() });
export type Leftover = z.infer<typeof leftoverSchema>;
export const leftoversSchema = z.array(leftoverSchema);

/** What became of a removed folder's copy on the hub, if it was to go too. */
export const removedSchema = z.object({ hubCopyDeleted: z.boolean() });
export type Removed = z.infer<typeof removedSchema>;

/** The answer to a change of shares: the revision it became. */
export const revisionSchema = z.object({ revision: z.number() });

export const sessionSchema = z.object({
  loggedIn: z.boolean(),
  passwordSet: z.boolean(),
  csrfToken: z.string().optional(),
});
export type Session = z.infer<typeof sessionSchema>;

export const enrollmentSchema = z.object({
  code: z.string(),
  expiresAt: z.number(),
  /** The Zentrale's version: the pairing command fetches that release's agent. */
  version: z.string(),
  /** SHA-256 of the private CA devices are told to trust, if the Zentrale has one. */
  caSha256: z.string().nullable(),
});
export type Enrollment = z.infer<typeof enrollmentSchema>;

export const enrollmentStatusSchema = z.object({ device: deviceSchema.nullable() });

export const eventSchema = z.object({
  id: z.number(),
  at: z.number(),
  deviceId: z.string().nullable(),
  folderId: z.string().nullable(),
  kind: z.string(),
  text: z.string(),
  /** The API token that changed the configuration; none in the browser and for other events. */
  token: z.string().nullish(),
});
export type ActivityEvent = z.infer<typeof eventSchema>;

export const syncStateSchema = z.enum([
  "idle",
  "scanning",
  "syncing",
  "waiting",
  "error",
  "unknown",
]);
export type SyncState = z.infer<typeof syncStateSchema>;

export const folderViewSchema = z.object({
  state: syncStateSchema,
  globalFiles: z.number(),
  globalBytes: z.number(),
  needFiles: z.number(),
  needBytes: z.number(),
  /** Reported by the device itself; missing from older agents. */
  needItems: z.number().optional(),
  localChanges: z.number().optional(),
  localChangesOnHub: z.number().optional(),
  errors: z.number(),
  error: z.string().optional(),
  /** Why Syncthing finds changes only when it scans; missing from older agents. */
  watchError: z.string().optional(),
});
export type FolderView = z.infer<typeof folderViewSchema>;

/** Whether a device took a folder offered to it; a phone accepts the invitation in its app. */
export const shareStateSchema = z.enum(["accepted", "offered", "unknown"]);
export type ShareState = z.infer<typeof shareStateSchema>;

export const completionSchema = z.object({
  percent: z.number(),
  needBytes: z.number(),
  needItems: z.number(),
  share: shareStateSchema.optional(),
});
export type Completion = z.infer<typeof completionSchema>;

export const conflictSchema = z.object({
  path: z.string(),
  original: z.string(),
  at: z.number(),
  deviceId: z.string().nullable(),
  size: z.number(),
  modified: z.number(),
  originalSize: z.number().nullable(),
  originalModified: z.number().nullable(),
});
export type Conflict = z.infer<typeof conflictSchema>;

/** An agent without a code waiting for approval (crates/zentrale/src/waiting.rs). */
export const waitingSchema = z.object({
  fingerprint: z.string(),
  name: z.string(),
  os: z.string(),
  syncthingId: z.string(),
  since: z.number(),
});
export type WaitingDevice = z.infer<typeof waitingSchema>;

/** A phone that knocked at the hub with its Syncthing ID (crates/zentrale/src/phones.rs). */
export const pendingPhoneSchema = z.object({
  syncthingId: z.string(),
  name: z.string(),
  /** Where it connected from, `ip:port`. */
  address: z.string(),
  since: z.number(),
});
export type PendingPhone = z.infer<typeof pendingPhoneSchema>;

const applyErrorsSchema = z.object({
  folders: z.record(z.string(), z.string()),
  device: z.string().optional(),
  /** About a folder it should not have any more. */
  other: z.string().optional(),
});

/** What is happening right now (crates/zentrale/src/live.rs), by the Zentrale's IDs. */
export const liveSchema = z.object({
  devices: z.record(
    z.string(),
    z.object({
      at: z.number(),
      folders: z.record(z.string(), folderViewSchema),
      canUpdate: z.boolean().optional(),
      /** The agent says why a folder is not complete and can revert local changes. */
      canExplain: z.boolean().optional(),
    }),
  ),
  hub: z.object({
    folders: z.record(z.string(), folderViewSchema),
    completion: z.record(z.string(), z.record(z.string(), completionSchema)),
  }),
  /** By device ID, as long as it reports them. */
  applyErrors: z.record(z.string(), applyErrorsSchema).optional(),
  conflicts: z.record(z.string(), z.array(conflictSchema)),
  waiting: z.array(waitingSchema).default([]),
  pending: z.array(pendingPhoneSchema).default([]),
});
export type Live = z.infer<typeof liveSchema>;

/** A `patch` is put together with the state before it first (backend/live.ts). */
export const uiMessageSchema = z.object({
  type: z.enum(["update", "patch"]),
  revision: z.number(),
  online: z.array(z.string()),
  status: liveSchema,
});
export type UiMessage = z.infer<typeof uiMessageSchema>;

/** Who made a version of a file: a device by its ID, or the server (crates/zentrale/src/why.rs). */
export const authorSchema = z.discriminatedUnion("kind", [
  z.object({ kind: z.literal("device"), id: z.string() }),
  z.object({ kind: z.literal("server") }),
]);
export type Author = z.infer<typeof authorSchema>;

export const whyVersionSchema = z.object({
  size: z.number(),
  modified: z.number().nullable(),
  deleted: z.boolean(),
  changedBy: authorSchema.nullable(),
});
export type WhyVersion = z.infer<typeof whyVersionSchema>;

export const reasonSchema = z.enum([
  "transferring",
  "waiting",
  "deletePending",
  "updating",
  "keptLocal",
  "localDeleted",
  "localOnly",
  "ignored",
  "failed",
]);
export type Reason = z.infer<typeof reasonSchema>;

export const whyItemSchema = z.object({
  path: z.string(),
  reason: reasonSchema,
  category: z.enum(["problem", "stuck", "normal", "info"]),
  device: whyVersionSchema.nullable(),
  server: whyVersionSchema.nullable(),
  newer: z.enum(["device", "server", "same"]).nullable(),
  failure: z.enum(["noPermission", "noSpace", "other"]).optional(),
  message: z.string().optional(),
});
export type WhyItem = z.infer<typeof whyItemSchema>;

/** Why a folder is not at 100 % on a device (`GET /api/folders/{id}/devices/{device}/why`). */
export const whySchema = z.object({
  source: z.enum(["device", "server"]),
  mode: modeSchema,
  items: z.array(whyItemSchema),
  conflicts: z.array(
    z.object({
      path: z.string(),
      original: z.string(),
      size: z.number(),
      modified: z.number(),
      changedBy: authorSchema.nullable(),
    }),
  ),
  truncated: z.boolean(),
  canRevert: z.boolean(),
  deviceError: z.string().optional(),
});
export type Why = z.infer<typeof whySchema>;

export const revertedSchema = z.object({ backups: z.array(z.string()) });

/** Proton-Prefixe in einem Ordner auf dem Hub. */
export const protonPrefixesSchema = z.array(z.string());

/** A directory on a device, for the folder picker; the agent lists it on request. */
export const directorySchema = z.object({
  path: z.string(),
  parent: z.string().nullable(),
  dirs: z.array(z.object({ name: z.string(), path: z.string() })),
  home: z.string().nullable(),
  roots: z.array(z.string()),
});
export type Directory = z.infer<typeof directorySchema>;

export const tokenScopeSchema = z.enum(["read", "manage"]);
export type TokenScope = z.infer<typeof tokenScopeSchema>;

/** An API token for scripts and AI assistants; the token itself is never listed. */
export const apiTokenSchema = z.object({
  id: z.string(),
  name: z.string(),
  scope: tokenScopeSchema,
  createdAt: z.number(),
  lastUsedAt: z.number().nullable(),
});
export type ApiToken = z.infer<typeof apiTokenSchema>;

/** A new token with its secret, shown this once. */
export const createdTokenSchema = apiTokenSchema.extend({ secret: z.string() });
export type CreatedToken = z.infer<typeof createdTokenSchema>;

/** What stays of a conflict; which is „newer“ the server decides from the files. */
export type Keep = "original" | "copy" | "newer" | "both";

/** One cell of the matrix as the API takes it; `mode: null` is "off". */
export type ShareChange = {
  folderId: string;
  deviceId: string;
  mode: Mode | null;
  path?: string;
};

export type FolderPatch = { label?: string; ignorePatterns?: string[]; versioning?: Versioning };

export type DevicePatch = { name?: string; kind?: DeviceKind; approved?: boolean };

export type Api = {
  session(): Promise<Session>;
  login(password: string): Promise<Session>;
  logout(): Promise<void>;
  overview(): Promise<Overview>;
  createFolder(label: string): Promise<Folder>;
  updateFolder(id: string, patch: FolderPatch): Promise<void>;
  /**
   * With `deleteHubCopy`, the copy on the hub goes too, with all its versions; if the hub does not
   * let go of it in time, the folder is removed all the same and the copy stays a leftover.
   */
  deleteFolder(id: string, deleteHubCopy?: boolean): Promise<Removed>;
  /** Directories on the hub that no folder uses any more. */
  leftovers(): Promise<Leftover[]>;
  deleteLeftover(name: string): Promise<void>;
  applyShares(changes: ShareChange[]): Promise<{ revision: number }>;
  updateDevice(id: string, patch: DevicePatch): Promise<Device>;
  deleteDevice(id: string): Promise<void>;
  /** Replaces the device's agent with the Zentrale's version; resolves when it is in place. */
  updateAgent(id: string): Promise<void>;
  /** The directory at `path` on the device; its home directory for an empty path. */
  browse(deviceId: string, path: string): Promise<Directory>;
  createEnrollment(): Promise<Enrollment>;
  enrollmentStatus(code: string): Promise<{ device: Device | null }>;
  approveWaiting(fingerprint: string): Promise<void>;
  rejectWaiting(fingerprint: string): Promise<void>;
  /** Adds a phone without an agent by its Syncthing ID, typed or from a knock at the hub. */
  addPhone(syncthingId: string, name?: string): Promise<Device>;
  /** Forgets a phone's knock at the hub; it shows up again when it knocks next time. */
  dismissPhone(syncthingId: string): Promise<void>;
  events(limit?: number): Promise<ActivityEvent[]>;
  status(): Promise<Live>;
  conflictContent(folderId: string, path: string): Promise<ConflictContent>;
  resolveConflict(folderId: string, path: string, keep: Keep): Promise<void>;
  versions(folderId: string): Promise<FileVersions[]>;
  /** Proton-Prefixe im Ordner auf dem Hub, relativ mit `/`. */
  protonPrefixes(folderId: string): Promise<string[]>;
  /** Legt Versionen in einem Aufruf zurück; jede aktuelle Datei wird vorher selbst Version. */
  restoreVersions(folderId: string, versions: VersionRef[]): Promise<void>;
  versionContent(folderId: string, version: VersionRef): Promise<VersionContent>;
  /** Wo der Browser die Datei einer Version herunterlädt. */
  versionFileUrl(folderId: string, version: VersionRef): string;
  /** Why the folder is not at 100 % on the device: at most `limit` files and their reasons. */
  why(folderId: string, deviceId: string, limit: number): Promise<Why>;
  /** The device gives up its own changes and takes the server's; resolves with its copies. */
  revert(folderId: string, deviceId: string): Promise<string[]>;
  tokens(): Promise<ApiToken[]>;
  createToken(name: string, scope: TokenScope): Promise<CreatedToken>;
  deleteToken(id: string): Promise<void>;
};

export class ApiError extends Error {
  constructor(
    readonly status: number,
    message: string,
  ) {
    super(message);
  }
}
