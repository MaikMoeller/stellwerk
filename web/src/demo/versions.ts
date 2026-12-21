import { type Api, ApiError, type FileVersions, type Folder } from "../api/types";

const DAY = 24 * 60 * 60;
const iso = (seconds: number) => new Date(seconds * 1000).toISOString();

type Seed = { path: string; deleted?: boolean; ago: [number, number][] };

/** Wovon der Hub Versionen hält: Verzeichnisse für den Baum, darunter gelöschte Dateien. */
const SEEDS: Record<string, Seed[]> = {
  projects: [
    {
      path: "haul/src/config.ts",
      ago: [
        [2 * 3600, 4_050],
        [DAY, 3_900],
        [9 * DAY, 3_700],
      ],
    },
    { path: "haul/src/routes/upload.ts", deleted: true, ago: [[26 * 3600, 2_310]] },
    { path: "haul/docs/old-notes.md", deleted: true, ago: [[4 * DAY, 980]] },
    {
      path: "design/logo.svg",
      ago: [
        [6 * DAY, 8_200],
        [40 * DAY, 7_900],
      ],
    },
    { path: "README.md", ago: [[3 * DAY, 12_400]] },
  ],
  documents: [
    { path: "Taxes/2025/Receipts.pdf", ago: [[5 * DAY, 2_400_000]] },
    { path: "Letters/2024/Termination.docx", deleted: true, ago: [[12 * DAY, 48_000]] },
  ],
};

/** Versionen, die der Hub von einigen Dateien hält. */
export function demoVersions(now: number): Record<string, FileVersions[]> {
  return Object.fromEntries(
    Object.entries(SEEDS).map(([folder, seeds]) => [
      folder,
      seeds.map((seed) => ({
        path: seed.path,
        deleted: seed.deleted ?? false,
        versions: seed.ago.map(([ago, size]) => ({
          versionTime: iso(now - ago),
          modTime: iso(now - ago - 300),
          size,
        })),
      })),
    ]),
  );
}

/** Text für Dateien, die man als Text zeigt; Binäres (PDF, DOCX) hat keinen. */
const demoText = (path: string, which: string) =>
  /\.(ts|md|svg)$/.test(path) ? `// ${path}\n// ${which}\n` : null;

/**
 * Versionen in der Demo: Wiederhergestellte gelöschte Dateien sind danach wieder da, wie auf
 * einem echten Hub; Herunterladen liefert den Demo-Text.
 */
export const demoVersionsApi = (
  versions: () => Record<string, FileVersions[]>,
  findFolder: (id: string) => Folder,
): Pick<Api, "versions" | "restoreVersions" | "versionContent" | "versionFileUrl"> => {
  const restored = new Set<string>();
  const find = (folderId: string, path: string) => {
    findFolder(folderId);
    const file = versions()[folderId]?.find((f) => f.path === path);
    if (!file) throw new ApiError(400, "no such version");
    return file;
  };
  return {
    versions: async (folderId) => {
      findFolder(folderId);
      return (versions()[folderId] ?? []).map((file) => ({
        ...structuredClone(file),
        deleted: file.deleted && !restored.has(`${folderId}/${file.path}`),
      }));
    },
    restoreVersions: async (folderId, chosen) => {
      for (const { path } of chosen) find(folderId, path);
      for (const { path } of chosen) restored.add(`${folderId}/${path}`);
    },
    versionContent: async (folderId, { path, versionTime }) => {
      const file = find(folderId, path);
      const size = file.versions.find((v) => v.versionTime === versionTime)?.size ?? 0;
      const modified = Math.floor(Date.parse(versionTime) / 1000);
      const deleted = file.deleted && !restored.has(`${folderId}/${path}`);
      return {
        version: { size, modified, text: demoText(path, `Fassung vom ${versionTime}`) },
        current: deleted
          ? null
          : {
              size: file.versions[0]?.size ?? 0,
              modified,
              text: demoText(path, "aktuelle Fassung"),
            },
      };
    },
    versionFileUrl: (_, { path, versionTime }) =>
      `data:application/octet-stream,${encodeURIComponent(demoText(path, `Fassung vom ${versionTime}`) ?? path)}`,
  };
};
