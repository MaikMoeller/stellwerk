import { z } from "zod";

/** Inhalte von Dateien im Ordner: Konflikte und Versionen. */
export const fileContentSchema = z.object({
  size: z.number(),
  modified: z.number(),
  text: z.string().nullable(),
});
export type FileContent = z.infer<typeof fileContentSchema>;

export const conflictContentSchema = z.object({
  original: fileContentSchema.nullable(),
  copy: fileContentSchema,
});
export type ConflictContent = z.infer<typeof conflictContentSchema>;

export const fileVersionsSchema = z.object({
  path: z.string(),
  /** Nicht mehr im Ordner: auf einem Gerät gelöscht, nur noch als Version da. */
  deleted: z.boolean(),
  versions: z.array(z.object({ versionTime: z.string(), modTime: z.string(), size: z.number() })),
});
export type FileVersions = z.infer<typeof fileVersionsSchema>;
/** Eine Version, wie die Liste sie nennt. */
export type VersionRef = { path: string; versionTime: string };

export const versionContentSchema = z.object({
  version: fileContentSchema,
  current: fileContentSchema.nullable(),
});
export type VersionContent = z.infer<typeof versionContentSchema>;
