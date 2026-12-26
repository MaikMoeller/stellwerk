import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import type { ReactNode } from "react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { ApiError } from "../api/types";
import { demoApi } from "../demo/api";
import { DeviceCard } from "./device-card";

const api = vi.hoisted(() => ({ updateAgent: vi.fn(), updateDevice: vi.fn() }));
vi.mock("../backend", () => ({ api }));
vi.mock("@tanstack/react-router", async (load) => ({
  ...(await load<typeof import("@tanstack/react-router")>()),
  Link: ({ children }: { children: ReactNode }) => <a href="/">{children}</a>,
}));

/** The demo's Steam Deck: online, with a folder that keeps its own version. */
async function show({
  version,
  canUpdate,
  online = true,
  approved = true,
}: {
  version: string;
  canUpdate: boolean;
  online?: boolean;
  approved?: boolean;
}) {
  const demo = demoApi();
  const overview = { ...(await demo.overview()), version };
  const live = await demo.status();
  const device = overview.devices.find((d) => d.id === "steamdeck");
  const status = live.devices.steamdeck;
  if (!device || !status) throw new Error("the demo has no Steam Deck");
  render(
    <QueryClientProvider client={new QueryClient()}>
      <DeviceCard
        overview={overview}
        live={{ ...live, devices: { ...live.devices, steamdeck: { ...status, canUpdate } } }}
        device={{ ...device, online, approved }}
        state={{ tone: "warn", text: "1 eigene Fassung", rank: 0 }}
        now={0}
      />
    </QueryClientProvider>,
  );
}

describe("DeviceCard", () => {
  afterEach(() => vi.clearAllMocks());

  it("updates the agent although a folder needs a look", async () => {
    api.updateAgent.mockResolvedValue(undefined);
    await show({ version: "9.0.0", canUpdate: true });
    expect(screen.getByRole("link", { name: "PAW Patrol World: eigene Fassung" })).toBeTruthy();
    await userEvent.click(screen.getByRole("button", { name: "Aktualisieren" }));
    expect(api.updateAgent).toHaveBeenCalledWith("steamdeck");
  });

  it("says why a device could not be unblocked", async () => {
    api.updateDevice.mockRejectedValue(new ApiError(502, "boom"));
    await show({ version: "0.1.0", canUpdate: true, approved: false });
    await userEvent.click(screen.getByRole("button", { name: "Entsperren" }));
    expect((await screen.findByRole("alert")).textContent).toContain("502");
  });

  it("leads to the update command although a folder needs a look", async () => {
    await show({ version: "9.0.0", canUpdate: false });
    expect(screen.getByRole("link", { name: "PAW Patrol World: eigene Fassung" })).toBeTruthy();
    expect(screen.getByRole("link", { name: "Update-Befehl" })).toBeTruthy();
  });

  it("offers no update to a current agent", async () => {
    await show({ version: "0.1.18", canUpdate: true });
    expect(screen.getByRole("link", { name: "PAW Patrol World: eigene Fassung" })).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Aktualisieren" })).toBeNull();
  });

  it("offers no update while the device is offline", async () => {
    await show({ version: "9.0.0", canUpdate: true, online: false });
    expect(screen.getByRole("link", { name: "PAW Patrol World: eigene Fassung" })).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Aktualisieren" })).toBeNull();
  });
});
