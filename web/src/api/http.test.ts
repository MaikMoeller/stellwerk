import { afterEach, describe, expect, it, vi } from "vitest";
import { httpApi } from "./http";
import { ApiError } from "./types";

const respond = (status: number, body: string, statusText = "") =>
  vi.stubGlobal(
    "fetch",
    vi.fn(async () => new Response(body || null, { status, statusText })),
  );

const failure = (promise: Promise<unknown>) =>
  promise.then(
    () => {
      throw new Error("expected a failure");
    },
    (error: unknown) => error,
  );

describe("httpApi", () => {
  afterEach(() => {
    vi.unstubAllGlobals();
  });

  it("turns the Zentrale's error body into an ApiError", async () => {
    respond(401, JSON.stringify({ error: "not logged in" }));
    const error = await failure(httpApi().overview());
    expect(error).toBeInstanceOf(ApiError);
    expect(error).toMatchObject({ status: 401, message: "not logged in" });
  });

  it("keeps the status when the body is not JSON", async () => {
    respond(502, "<html>Bad Gateway</html>", "Bad Gateway");
    const error = await failure(httpApi().overview());
    expect(error).toBeInstanceOf(ApiError);
    expect(error).toMatchObject({ status: 502, message: "Bad Gateway" });
  });

  it("says when the server could not delete a removed folder's copy", async () => {
    respond(200, JSON.stringify({ hubCopyDeleted: false }));
    await expect(httpApi().deleteFolder("f", true)).resolves.toEqual({ hubCopyDeleted: false });
    expect(fetch).toHaveBeenCalledWith("/api/folders/f?hubCopy=delete", expect.anything());
    vi.stubGlobal("fetch", async () => new Response(null, { status: 204 }));
    await expect(httpApi().deleteFolder("f")).resolves.toEqual({ hubCopyDeleted: false });
  });

  it.each([
    ["an hour behind", -3600],
    ["right", 0],
    ["a day ahead", 86_400],
  ])("counts a pairing code down by a browser clock that is %s", async (_clock, off) => {
    const server = Math.floor(Date.now() / 1000) - off;
    const code = { code: "A", expiresAt: server + 900, version: "0.4.0", caSha256: null };
    const headers = { Date: new Date(server * 1000).toUTCString() };
    vi.stubGlobal("fetch", async () => new Response(JSON.stringify(code), { headers }));
    const { expiresAt } = await httpApi().createEnrollment();
    expect(Math.abs(expiresAt - (Date.now() / 1000 + 900))).toBeLessThan(4);
  });

  it("checks the revision an apply returns", async () => {
    respond(200, JSON.stringify({ revision: 7 }));
    await expect(httpApi().applyShares([])).resolves.toEqual({ revision: 7 });
    respond(200, JSON.stringify({ rev: 7 }));
    await expect(httpApi().applyShares([])).rejects.toThrow();
  });
});
