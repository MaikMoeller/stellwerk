import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { Device, Live, Overview } from "../api/types";
import { UpdateAll } from "./update-all";

const api = vi.hoisted(() => ({ updateAgent: vi.fn() }));
vi.mock("../backend", () => ({ api }));

const device = (id: string) =>
  ({ id, name: id, approved: true, online: true, agentVersion: "0.1.13" }) as Device;
const overview = { version: "0.1.15", devices: [device("a"), device("b")] } as Overview;
const live = (canUpdate: boolean) =>
  ({
    devices: {
      a: { at: 1, folders: {}, canUpdate },
      b: { at: 1, folders: {}, canUpdate },
    },
  }) as unknown as Live;
const show = (l: Live) =>
  render(
    <QueryClientProvider client={new QueryClient()}>
      <UpdateAll overview={overview} live={l} />
    </QueryClientProvider>,
  );

describe("UpdateAll", () => {
  afterEach(() => vi.clearAllMocks());

  it("is not there while no agent can update itself", () => {
    show(live(false));
    expect(screen.queryByRole("button")).toBeNull();
  });

  it("updates every agent that can and says how many went through", async () => {
    api.updateAgent.mockResolvedValueOnce(undefined).mockRejectedValueOnce(new Error("offline"));
    show(live(true));
    await userEvent.setup().click(screen.getByRole("button", { name: /Alle aktualisieren \(2\)/ }));
    expect(api.updateAgent.mock.calls).toEqual([["a"], ["b"]]);
    expect((await screen.findByText(/1 aktualisiert, 1 fehlgeschlagen/)).textContent).toBeTruthy();
  });
});

describe("UpdateAll mit einem Agent", () => {
  afterEach(() => vi.clearAllMocks());

  it("spricht von einem Agent in der Einzahl", async () => {
    api.updateAgent.mockResolvedValueOnce(undefined);
    const one = { version: "0.1.15", devices: [device("a")] } as Overview;
    render(
      <QueryClientProvider client={new QueryClient()}>
        <UpdateAll overview={one} live={live(true)} />
      </QueryClientProvider>,
    );
    await userEvent.setup().click(screen.getByRole("button", { name: /Alle aktualisieren \(1\)/ }));
    expect((await screen.findByRole("status")).textContent).toMatch(/^1 Agent aktualisiert\./);
  });
});
