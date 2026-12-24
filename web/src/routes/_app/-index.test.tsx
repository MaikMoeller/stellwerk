import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { act, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import type { ComponentType, ReactNode } from "react";
import { beforeAll, expect, it, vi } from "vitest";
import type { Api, Folder, Overview } from "../../api/types";
import { ApiError } from "../../api/types";
import { overviewQuery } from "../../backend/queries";
import { DraftsProvider } from "../../components/drafts";
import { demoState } from "../../demo/fixtures";
import { Route } from "./index";

const api = vi.hoisted(() => ({}) as Record<string, ReturnType<typeof vi.fn>>);
vi.mock("../../backend", () => ({ api: api as unknown as Api }));
vi.mock("@tanstack/react-router", async (original) => ({
  ...(await original<object>()),
  Link: ({ children }: { children: ReactNode }) => <a href="/x">{children}</a>,
}));

const demo = demoState(1_000_000);
const laptop = demo.devices.filter((d) => d.id === "laptop");
const empty: Overview = {
  version: "0.1.0",
  revision: 1,
  hub: { syncthingId: "HUB", address: "tcp://hub:22001", freeBytes: null },
  devices: [],
  folders: [],
  shares: [],
};
const enrollment = {
  code: "A",
  expiresAt: Date.now() / 1000 + 900,
  version: "0.4.0",
  caSha256: null,
};
const Page = Route.options.component as ComponentType & { preload?: () => Promise<unknown> };
// The router loads a page's component on demand, the first time slower than a test waits.
beforeAll(() => Page.preload?.());

/** The overview of a new server; `server.overview` is what it answers next. */
const show = async (overview: Overview) => {
  const server = { overview };
  api.overview = vi.fn(async () => server.overview);
  api.status = vi.fn(() => new Promise(() => {}));
  api.events = vi.fn(async () => []);
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  render(
    <QueryClientProvider client={client}>
      <DraftsProvider>
        <Page />
      </DraftsProvider>
    </QueryClientProvider>,
  );
  await screen.findByText("So geht es los");
  const reload = () => act(() => client.invalidateQueries({ queryKey: overviewQuery.queryKey }));
  return { server, reload };
};
/** The button in the card, not the one in the page's head. */
const inCard = (name: string) => screen.getAllByRole("button", { name }).at(-1) as HTMLElement;
const ticks = () => screen.findAllByRole("img", { name: "Erledigt", hidden: true });

it("goes on with the new device after its step is ticked off", async () => {
  const { server, reload } = await show(empty);
  api.createEnrollment = vi.fn(async () => enrollment);
  api.enrollmentStatus = vi.fn(async () => ({ device: laptop[0] }));
  await userEvent.click(inCard("Gerät koppeln"));
  await screen.findByText(/Welche Ordner/);
  server.overview = { ...empty, devices: laptop };
  await reload();
  await ticks();
  expect(screen.queryByText(/Welche Ordner/)).not.toBeNull();
});

it("says why a new folder's path was refused, though the folder is there", async () => {
  const { server } = await show({ ...empty, devices: laptop });
  const folder = { ...(demo.folders[0] as Folder), id: "n", label: "Neu" };
  api.createFolder = vi.fn(async () => {
    server.overview = { ...server.overview, folders: [folder] };
    return folder;
  });
  api.applyShares = vi.fn(async () => {
    throw new ApiError(400, "path refused");
  });
  await userEvent.click(inCard("Neuer Ordner"));
  await userEvent.type(screen.getByLabelText("Name"), "Neu");
  await userEvent.click(screen.getByRole("button", { name: "Anlegen" }));
  await waitFor(async () => expect(await ticks()).toHaveLength(2));
  expect(screen.queryByText("path refused")).not.toBeNull();
});

it.each([
  ["Gerät koppeln", []],
  ["Neuer Ordner", laptop],
])("gives the focus back to the button in the card: %s", async (name, devices) => {
  await show({ ...empty, devices });
  api.createEnrollment = vi.fn(async () => enrollment);
  api.enrollmentStatus = vi.fn(async () => ({ device: null }));
  const opener = inCard(name);
  await userEvent.click(opener);
  await screen.findByRole("dialog");
  await userEvent.keyboard("{Escape}");
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  await waitFor(() => expect(document.activeElement).toBe(opener));
});
