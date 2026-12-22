import { QueryClient } from "@tanstack/react-query";
import { expect, it, vi } from "vitest";
import { ApiError, type Session } from "../api/types";
import { sessionQuery } from "./queries";
import { currentSession } from "./session";

const holder = vi.hoisted(() => ({ api: { session: vi.fn() } }));
vi.mock(".", () => ({ api: holder.api }));

const session = (loggedIn: boolean): Session => ({ loggedIn, passwordSet: true });
const minutesAgo = { updatedAt: Date.now() - 600_000 };

it("keeps someone logged in while the server restarts", async () => {
  for (const error of [new TypeError("Failed to fetch"), new ApiError(502, "Bad Gateway")]) {
    const client = new QueryClient();
    client.setQueryData(sessionQuery.queryKey, session(true), minutesAgo);
    holder.api.session.mockRejectedValue(error);
    expect((await currentSession(client)).loggedIn).toBe(true);
  }
});

it("asks again once the session is old, and believes the answer", async () => {
  const client = new QueryClient();
  client.setQueryData(sessionQuery.queryKey, session(true), minutesAgo);
  holder.api.session.mockResolvedValue(session(false));
  expect((await currentSession(client)).loggedIn).toBe(false);
});

it("fails on the first load, where nobody is known yet", async () => {
  holder.api.session.mockRejectedValue(new ApiError(502, "Bad Gateway"));
  await expect(currentSession(new QueryClient())).rejects.toThrow("Bad Gateway");
});
