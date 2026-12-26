import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { act, render, screen } from "@testing-library/react";
import type { ComponentType, ReactNode } from "react";
import { beforeEach, expect, it, vi } from "vitest";
import { ApiError, type Live } from "../api/types";
import { DraftsProvider } from "../components/drafts";
import { demoApi } from "../demo/api";
import { Route as DevicePage } from "./_app/devices/$deviceId";
import { Route as Devices } from "./_app/devices/index";
import { Route as FolderPage } from "./_app/folders/$folderId";
import { Route as Folders } from "./_app/folders/index";
import { Route as Overview } from "./_app/index";

const holder = vi.hoisted(() => ({ api: {} as Record<string, unknown> }));
vi.mock("../backend", () => ({ api: holder.api }));
vi.mock("@tanstack/react-router", async (load) => ({
  ...(await load<typeof import("@tanstack/react-router")>()),
  Link: ({ children }: { children: ReactNode }) => <span>{children}</span>,
  useNavigate: () => () => undefined,
}));

const pages = { DevicePage, Devices, FolderPage, Folders, Overview };
type Page = { options: { component?: unknown }; useParams: unknown; useSearch?: unknown };

beforeEach(() => vi.restoreAllMocks());

/** The page with everything loaded but the state of the devices. */
async function show(route: unknown, status: () => Promise<Live>) {
  const demo = demoApi();
  const overview = async () => {
    const all = await demo.overview();
    // Nothing else that needs the person, so „nothing to do“ would be all there is to say.
    return { ...all, devices: all.devices.map((d) => ({ ...d, agentVersion: "" })) };
  };
  Object.assign(holder.api, demo, { overview, status });
  const page = route as Page;
  const params = { folderId: "music", deviceId: "laptop" };
  vi.spyOn(page as { useParams: () => unknown }, "useParams").mockReturnValue(params);
  vi.spyOn(page as unknown as { useSearch: () => unknown }, "useSearch").mockReturnValue({});
  const Component = page.options.component as ComponentType & { preload?: () => Promise<void> };
  await Component.preload?.();
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  await act(async () => {
    render(
      <QueryClientProvider client={client}>
        <DraftsProvider>
          <Component />
        </DraftsProvider>
      </QueryClientProvider>,
    );
  });
}

const claims = () =>
  screen
    .queryAllByText(/^(Synchron|Nichts zu tun\.|Offline · vollständig)$/)
    .map((e) => e.textContent);

it.each(Object.entries(pages))("%s says that the state is unknown", async (_name, page) => {
  await show(page, () => Promise.reject(new ApiError(500, "boom")));
  expect((await screen.findByRole("alert")).textContent).toContain("500");
  expect(claims()).toEqual([]);
});

it.each(Object.entries(pages))(
  "%s claims nothing just after the server started",
  async (_name, page) => {
    await show(page, async () => ({
      devices: {},
      hub: { folders: {}, completion: {} },
      conflicts: {},
      waiting: [],
      pending: [],
    }));
    expect((await screen.findAllByText(/unbekannt/)).length).toBeGreaterThan(0);
    expect(claims()).toEqual([]);
  },
);
