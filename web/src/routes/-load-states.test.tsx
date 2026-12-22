import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { act, render, screen } from "@testing-library/react";
import type { ComponentType } from "react";
import { expect, it, vi } from "vitest";
import { ApiError } from "../api/types";
import { demoApi } from "../demo/api";
import { Route as Conflicts } from "./_app/conflicts";
import { Route as DevicePage } from "./_app/devices/$deviceId";
import { Route as Devices } from "./_app/devices/index";
import { Route as FolderPage } from "./_app/folders/$folderId";
import { Route as FilesPage } from "./_app/folders/$folderId_.devices.$deviceId";
import { Route as Folders } from "./_app/folders/index";

const holder = vi.hoisted(() => ({ api: {} as Record<string, unknown> }));
vi.mock("../backend", () => ({ api: holder.api }));

const failed = () => Promise.reject(new ApiError(500, "boom"));
const never = () => new Promise(() => undefined);

type Page = { options: { component?: unknown }; useParams: unknown; useSearch?: unknown };

async function show(route: Page, overview: () => Promise<unknown>) {
  Object.assign(holder.api, demoApi(), { overview });
  vi.spyOn(route as { useParams: () => unknown }, "useParams").mockReturnValue({});
  vi.spyOn(route as { useSearch: () => unknown }, "useSearch").mockReturnValue({});
  const Component = route.options.component as ComponentType & { preload?: () => Promise<void> };
  // Pages are loaded lazily, which takes its time on a busy machine.
  await Component.preload?.();
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  await act(async () => {
    render(
      <QueryClientProvider client={client}>
        <Component />
      </QueryClientProvider>,
    );
  });
}

vi.mock("@tanstack/react-router", async (load) => ({
  ...(await load<typeof import("@tanstack/react-router")>()),
  useNavigate: () => () => undefined,
}));

const pages = { Conflicts, DevicePage, Devices, FilesPage, FolderPage, Folders };

it.each(Object.entries(pages))("%s says that it is loading", async (_name, page) => {
  await show(page as unknown as Page, never);
  expect((await screen.findByRole("status")).textContent).toBe("Lädt …");
  expect(screen.queryByText(/Keine Konflikte/)).toBeNull();
});

it.each(Object.entries(pages))("%s says why it could not load", async (_name, page) => {
  await show(page as unknown as Page, failed);
  expect((await screen.findByRole("alert")).textContent).toContain("500");
  expect(screen.queryByText(/Keine Konflikte/)).toBeNull();
});
