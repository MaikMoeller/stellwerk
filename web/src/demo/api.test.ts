import { describe, expect, it } from "vitest";
import { demoApi } from "./api";

describe("demoApi", () => {
  it("never reuses a folder id after a removal", async () => {
    const api = demoApi();
    const first = await api.createFolder("A");
    await api.createFolder("B");
    await api.deleteFolder(first.id);
    await api.createFolder("C");
    const ids = (await api.overview()).folders.map((f) => f.id);
    expect(new Set(ids).size).toBe(ids.length);
  });

  it("shows a new token's secret once and forgets a revoked one", async () => {
    const api = demoApi();
    const created = await api.createToken("script", "read");
    expect(created.secret).toMatch(/^stw_/);
    expect((await api.tokens()).find((t) => t.id === created.id)).not.toHaveProperty("secret");
    await api.deleteToken(created.id);
    expect((await api.tokens()).some((t) => t.id === created.id)).toBe(false);
  });

  it("forgets the conflicts of a removed folder, as the server does", async () => {
    const api = demoApi();
    expect((await api.status()).conflicts.projects).toHaveLength(1);
    await api.deleteFolder("projects");
    const { conflicts, hub } = await api.status();
    expect(conflicts).toEqual({});
    expect(hub.folders).not.toHaveProperty("projects");
  });

  it.each([
    ["workbench", "~/Music"],
    ["workbench", "~/Music/live/"],
    ["workbench", "/home/demo/Music/./live"],
    ["laptop", "c:/users/TRISTAN/music"],
  ])("refuses a path on %s that another folder uses: %s", async (deviceId, path) => {
    const api = demoApi();
    const { revision } = await api.overview();
    const change = { folderId: "photos", deviceId, mode: "sendReceive" as const, path };
    await expect(api.applyShares([change])).rejects.toThrow(/would share a directory/);
    expect((await api.overview()).revision).toBe(revision);
  });

  // Wie der Server (share_paths.rs, `from_a_root`).
  it.each([
    ["workbench", "Photos"],
    ["laptop", "\\Photos"],
  ])("refuses a relative path on %s: %s", async (deviceId, path) => {
    const change = { folderId: "photos", deviceId, mode: "sendReceive" as const, path };
    await expect(demoApi().applyShares([change])).rejects.toThrow(/a path starts with/);
  });

  it("takes a path next to the others, and another case of the letters on Linux", async () => {
    const api = demoApi();
    const change = { folderId: "photos", deviceId: "workbench", mode: "sendReceive" as const };
    await api.applyShares([{ ...change, path: "~/Music 2" }]);
    await api.applyShares([{ ...change, path: "~/music" }]);
    const shares = (await api.overview()).shares.filter((s) => s.folderId === "photos");
    expect(shares.find((s) => s.deviceId === "workbench")?.path).toBe("~/music");
  });
});
