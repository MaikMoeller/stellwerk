import { QueryClient, QueryClientProvider, useQuery } from "@tanstack/react-query";
import { act, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import type { ReactNode } from "react";
import { beforeEach, expect, it, vi } from "vitest";
import { ApiError } from "../api/types";
import { overviewQuery } from "../backend/queries";
import { demoApi } from "../demo/api";
import { DraftsProvider } from "./drafts";
import { FolderDevices } from "./folder-devices";
import { Matrix } from "./matrix";
import { SidebarFooter } from "./sidebar";

const holder = vi.hoisted(() => ({ api: {} as Record<string, unknown> }));
vi.mock("../backend", () => ({ api: holder.api }));
vi.mock("@tanstack/react-router", async (load) => ({
  ...(await load<typeof import("@tanstack/react-router")>()),
  Link: ({ children }: { children: ReactNode }) => <span>{children}</span>,
  useNavigate: () => async () => undefined,
}));

const demo = { current: demoApi() };
beforeEach(() => {
  demo.current = demoApi();
  Object.assign(holder.api, demo.current);
  vi.spyOn(window, "matchMedia").mockReturnValue(
    Object.assign(new EventTarget(), { matches: true }) as unknown as MediaQueryList,
  );
});

function Page({ folder: shown }: { folder?: string | undefined }) {
  const { data: overview } = useQuery(overviewQuery);
  const folder = overview?.folders.find((f) => f.id === shown);
  if (!overview) return null;
  return folder ? (
    <FolderDevices overview={overview} live={undefined} folder={folder} />
  ) : (
    <Matrix overview={overview} />
  );
}

/** Opens the page as after a reload: nothing is left but what the tab keeps. */
function open(folder?: string) {
  const client = new QueryClient();
  const { unmount } = render(
    <QueryClientProvider client={client}>
      <DraftsProvider>
        <Page folder={folder} />
        <SidebarFooter link="open" />
      </DraftsProvider>
    </QueryClientProvider>,
  );
  return { close: unmount, reload: () => act(() => client.invalidateQueries()) };
}

const cell = (mode: string) =>
  screen.findByRole("button", { name: new RegExp(`^Photos auf laptop: ${mode}`) });

async function pick(from: string, to: string) {
  await userEvent.click(await cell(from));
  await userEvent.click(await screen.findByRole("menuitemradio", { name: to }));
}

const elsewhere = (mode: "sendReceive" | null) =>
  demo.current.applyShares([{ folderId: "photos", deviceId: "laptop", mode }]);

it.each([
  ["Discard", () => userEvent.click(screen.getByRole("button", { name: "Verwerfen" }))],
  ["another edit", () => pick("Beides", "Senden")],
])("forgets the error of the last try with %s", async (_what, act) => {
  holder.api.applyShares = async () => {
    throw new ApiError(400, "path refused");
  };
  open();
  await pick("Aus", "Beides");
  await userEvent.click(screen.getByRole("button", { name: "Anwenden" }));
  await screen.findByText("path refused");
  await act();
  expect(screen.queryByText("path refused")).toBeNull();
});

it("forgets a change that someone else made meanwhile, also once they take it back", async () => {
  const { reload } = open();
  await pick("Aus", "Beides");
  await elsewhere("sendReceive");
  await reload();
  await waitFor(() => expect(screen.queryByText(/ungespeicherte Änderung/)).toBeNull());
  await elsewhere(null);
  await reload();
  expect(await cell("Aus")).toBeTruthy();
  expect(screen.queryByText(/ungespeicherte Änderung/)).toBeNull();
});

it("keeps the matrix' draft through a reload, until it is discarded", async () => {
  const first = open();
  await pick("Aus", "Beides");
  await userEvent.type(screen.getByRole("textbox", { name: "Photos auf laptop" }), "~/Bilder");
  first.close();

  const second = open();
  expect(await cell("Beides")).toBeTruthy();
  const path = screen.getByRole("textbox", { name: "Photos auf laptop" });
  expect((path as HTMLInputElement).value).toBe("~/Bilder");
  await userEvent.click(screen.getByRole("button", { name: "Verwerfen" }));
  second.close();

  open();
  expect(await cell("Aus")).toBeTruthy();
});

it("keeps what was typed on a folder's page through a reload", async () => {
  const first = open("projects");
  const path = () => screen.findByLabelText("Pfad auf laptop") as Promise<HTMLInputElement>;
  await userEvent.type(await path(), "-neu");
  const typed = (await path()).value;
  first.close();
  open("projects");
  expect((await path()).value).toBe(typed);
});

it("forgets the draft on logging out", async () => {
  const first = open();
  await pick("Aus", "Beides");
  await userEvent.click(screen.getByRole("button", { name: "Abmelden" }));
  first.close();
  open();
  expect(await cell("Aus")).toBeTruthy();
});

it.each(["{", '{"cells":[["a","sideways"]]}', "null"])(
  "starts without a draft it cannot read: %s",
  async (kept) => {
    sessionStorage.setItem("stellwerk-drafts", kept);
    open();
    expect(await cell("Aus")).toBeTruthy();
  },
);
