import { onlineManager, QueryClient, QueryClientProvider, useQuery } from "@tanstack/react-query";
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type { Folder, ShareChange } from "../api/types";
import { overviewQuery } from "../backend/queries";
import { demoApi } from "../demo/api";
import { DraftsProvider } from "./drafts";
import { FolderDevices } from "./folder-devices";
import { Matrix } from "./matrix";

const holder = vi.hoisted(() => ({ api: {} as Record<string, unknown> }));
vi.mock("../backend", () => ({ api: holder.api }));
vi.mock("@tanstack/react-router", async (load) => ({
  ...(await load<typeof import("@tanstack/react-router")>()),
  Link: ({ children }: { children: React.ReactNode }) => <span>{children}</span>,
}));

/** Saving waits until `answer` is called, so the test can edit meanwhile. */
function slowApi({ fails = false } = {}) {
  const demo = demoApi();
  const waiting: (() => void)[] = [];
  const applyShares = vi.fn(async (changes: ShareChange[]) => {
    await new Promise<void>((done) => waiting.push(done));
    if (fails) throw new Error("boom");
    return demo.applyShares(changes);
  });
  Object.assign(holder.api, demo, { applyShares });
  return { demo, applyShares, answer: () => act(async () => waiting.shift()?.()) };
}

type Screen = "phone" | "tablet";

/** Shows the page on this screen; the returned function changes it, as turning a phone does. */
function onScreen(first: Screen) {
  const media = Object.assign(new EventTarget(), { matches: first === "tablet" });
  vi.spyOn(window, "matchMedia").mockReturnValue(media as unknown as MediaQueryList);
  return (next: Screen) =>
    act(() => {
      media.matches = next === "tablet";
      media.dispatchEvent(new Event("change"));
    });
}

function Page({ folder }: { folder?: string | undefined }) {
  const { data: overview } = useQuery(overviewQuery);
  const [away, setAway] = useState(false);
  if (!overview) return null;
  const shown = overview.folders.find((f: Folder) => f.id === folder);
  return (
    <>
      <button type="button" onClick={() => setAway(!away)}>
        Seite wechseln
      </button>
      {away ? null : shown ? (
        <FolderDevices overview={overview} live={undefined} folder={shown} />
      ) : (
        <Matrix overview={overview} />
      )}
    </>
  );
}

function show(folder?: string) {
  const client = new QueryClient();
  render(
    <QueryClientProvider client={client}>
      <DraftsProvider>
        <Page folder={folder} />
      </DraftsProvider>
    </QueryClientProvider>,
  );
  return { reload: () => act(() => client.invalidateQueries()) };
}

const click = (name: string) => userEvent.click(screen.getByRole("button", { name }));
const saveButton = () => screen.getByRole<HTMLButtonElement>("button", { name: "Speichern" });
/** Opens the menu of the cell `cellLabel`, which shows `from`, and picks `to`. */
async function pick(cellLabel: string, from: string, to: string) {
  await userEvent.click(await cell(new RegExp(`^${cellLabel}: ${from}`)));
  await userEvent.click(await screen.findByRole("menuitemradio", { name: to }));
}

const cell = (name: RegExp) => screen.findByRole("button", { name });

afterEach(() => onlineManager.setOnline(true));
beforeEach(() => {
  for (const key of Object.keys(holder.api)) delete holder.api[key];
});

it("keeps what was changed in the matrix while the draft was being applied", async () => {
  const { demo, applyShares, answer } = slowApi();
  show();
  await pick("Photos auf laptop", "Aus", "Beides");
  await userEvent.click(screen.getByRole("button", { name: "Anwenden" }));
  await pick("Music auf office-pc", "Aus", "Beides");
  await answer();

  await screen.findByText("1 ungespeicherte Änderung.");
  await cell(/^Music auf office-pc: Beides/);
  await cell(/^Photos auf laptop: Beides/);
  expect(applyShares).toHaveBeenCalledTimes(1);
  expect(
    (await demo.overview()).shares.some((s) => s.folderId === "music" && s.deviceId === "office"),
  ).toBe(false);
});

it("keeps a cell set back while its change was being applied", async () => {
  const { answer } = slowApi();
  show();
  await pick("Photos auf laptop", "Aus", "Beides");
  await userEvent.click(screen.getByRole("button", { name: "Anwenden" }));
  await pick("Photos auf laptop", "Beides", "Aus");
  await answer();
  await screen.findByText("1 ungespeicherte Änderung.");
  await cell(/^Photos auf laptop: Aus/);
});

it("keeps what was changed on the folder page while it was being saved", async () => {
  const { answer } = slowApi();
  show("projects");
  const path = await screen.findByLabelText("Pfad auf laptop");
  await userEvent.type(path, "-a");
  await userEvent.click(screen.getByRole("button", { name: "Speichern" }));
  await userEvent.type(path, "b");
  await answer();
  await waitFor(() =>
    expect(screen.getByRole<HTMLButtonElement>("button", { name: "Speichern" }).disabled).toBe(
      false,
    ),
  );
  expect((path as HTMLInputElement).value).toMatch(/-ab$/);
});

it.each([false, true])(
  "forgets a cell clicked back meanwhile (applying fails: %s)",
  async (fails) => {
    const { demo, answer } = slowApi({ fails });
    const { reload } = show();
    await pick("Photos auf laptop", "Aus", "Beides");
    await click("Anwenden");
    await pick("Music auf office-pc", "Aus", "Beides");
    await pick("Music auf office-pc", "Beides", "Aus");
    await pick("Photos auf laptop", "Beides", "Aus");
    await answer();
    // Set back while it was sent: an edit if that was saved, none if not.
    const left = fails ? null : "1 ungespeicherte Änderung.";
    await waitFor(() =>
      expect(screen.queryByText(/ungespeicherte/)?.textContent ?? null).toBe(left),
    );

    // Shared by someone else later: nothing of the draft may stand against it.
    await demo.applyShares([
      { folderId: "music", deviceId: "office", mode: "sendReceive" },
      { folderId: "photos", deviceId: "laptop", mode: "sendReceive" },
    ]);
    await reload();
    await cell(/^Music auf office-pc: Beides/);
    await cell(fails ? /^Photos auf laptop: Beides/ : /^Photos auf laptop: Aus/);
  },
  15_000,
);

it("fixes the path of a share under way", async () => {
  const { applyShares, answer } = slowApi();
  show();
  await pick("Photos auf laptop", "Aus", "Beides");
  const field = screen.getByRole<HTMLInputElement>("textbox", { name: /Photos.*laptop/ });
  await userEvent.type(field, "~/Bilder");
  await click("Anwenden");
  await userEvent.type(field, "/Alle");
  expect(field.disabled).toBe(true);
  await answer();
  expect(applyShares.mock.calls[0]?.[0]).toMatchObject([{ path: "~/Bilder" }]);
});

it("keeps a cell set back after leaving the page while its change was applied", async () => {
  const { answer } = slowApi();
  show();
  await pick("Photos auf laptop", "Aus", "Beides");
  await click("Anwenden");
  await click("Seite wechseln");
  await click("Seite wechseln");
  expect(screen.getByRole<HTMLButtonElement>("button", { name: "Anwenden" }).disabled).toBe(true);
  await pick("Photos auf laptop", "Beides", "Aus");
  await answer();
  await screen.findByText("1 ungespeicherte Änderung.");
  await cell(/^Photos auf laptop: Aus/);
});

it("sends only what was there at the click, also once the browser is online again", async () => {
  const { applyShares, answer } = slowApi();
  show();
  await pick("Photos auf laptop", "Aus", "Beides");
  onlineManager.setOnline(false);
  await click("Anwenden");
  await pick("Music auf office-pc", "Aus", "Beides");
  await act(async () => onlineManager.setOnline(true));
  await waitFor(() => expect(applyShares).toHaveBeenCalled());
  await answer();
  expect(applyShares.mock.calls[0]?.[0]).toHaveLength(1);
  await screen.findByText("1 ungespeicherte Änderung.");
});

it.each([false, true])(
  "follows a mode changed elsewhere after typing a path (saving fails: %s)",
  async (fails) => {
    const { demo, answer } = slowApi({ fails });
    const { reload } = show("projects");
    const path = await screen.findByLabelText("Pfad auf laptop");
    await userEvent.type(path, "-a");
    await click("Speichern");
    await userEvent.type(path, fails ? "{Backspace}{Backspace}" : "b{Backspace}");
    await answer();
    await demo.applyShares([{ folderId: "projects", deviceId: "laptop", mode: "receiveOnly" }]);
    await reload();
    await waitFor(() => expect(saveButton().disabled).toBe(true));
    expect(screen.queryByRole("button", { name: "Verwerfen" })).toBeNull();
  },
  15_000,
);

const pathOnLaptop = () => screen.findByLabelText<HTMLInputElement>("Pfad auf laptop");
const setPath = async (value: string) =>
  fireEvent.change(await pathOnLaptop(), { target: { value } });

it("keeps a path set back on the folder page while it was being saved", async () => {
  const { answer } = slowApi();
  show("projects");
  const old = (await pathOnLaptop()).value;
  await setPath("D:/new");
  await click("Speichern");
  await setPath(old);
  await answer();
  await waitFor(() => expect(saveButton().disabled).toBe(false));
  expect((await pathOnLaptop()).value).toBe(old);
});

it("saves nothing twice after leaving the folder page and coming back", async () => {
  slowApi();
  show("projects");
  await setPath("D:/new");
  await click("Speichern");
  await click("Seite wechseln");
  await click("Seite wechseln");
  expect((await pathOnLaptop()).value).toBe("D:/new");
  expect(saveButton().disabled).toBe(true);
});

it("saves the folder page as it was at the click, also once the browser is online again", async () => {
  const { applyShares } = slowApi();
  show("projects");
  await setPath("D:/new");
  onlineManager.setOnline(false);
  await click("Speichern");
  await setPath("D:/later");
  await act(async () => onlineManager.setOnline(true));
  await waitFor(() => expect(applyShares).toHaveBeenCalled());
  expect(applyShares.mock.calls[0]?.[0]).toMatchObject([{ path: "D:/new" }]);
});

it("follows a path changed elsewhere after its own was set back and saving failed", async () => {
  const { demo, answer } = slowApi({ fails: true });
  const { reload } = show("projects");
  const old = (await pathOnLaptop()).value;
  await setPath("D:/new");
  await click("Speichern");
  await setPath(old);
  await answer();
  await screen.findByText("boom");
  await demo.applyShares([
    { folderId: "projects", deviceId: "laptop", mode: "sendReceive", path: "D:/elsewhere" },
  ]);
  await reload();
  await waitFor(async () => expect((await pathOnLaptop()).value).toBe("D:/elsewhere"));
});

/** Unfolds the devices without the folder on a phone, where laptop has no Photos yet. */
const openOthers = async () => {
  const photos = await screen.findByRole("listitem", { name: "Photos" });
  await userEvent.click(within(photos).getByRole("button", { name: /ohne diesen Ordner/ }));
};

it("folds the devices without a folder on a phone", async () => {
  slowApi();
  onScreen("phone");
  show();
  await screen.findByRole("combobox", { name: /Photos.*macbook/ });
  expect(screen.queryByRole("combobox", { name: /Photos.*laptop/ })).toBeNull();
  await openOthers();
  expect(screen.getByRole("combobox", { name: /Photos.*laptop/ })).toBeTruthy();
});

it("keeps a mode picked back on a phone while its change was being applied", async () => {
  const { answer } = slowApi();
  onScreen("phone");
  show();
  await openOthers();
  const pick = async (mode: RegExp) => {
    await userEvent.click(await screen.findByRole("combobox", { name: /Photos.*laptop/ }));
    await userEvent.click(await screen.findByRole("option", { name: mode }));
  };
  await pick(/^Beides/);
  await click("Anwenden");
  await pick(/^Aus/);
  await answer();
  await screen.findByText("1 ungespeicherte Änderung.");
  expect(screen.getByRole("combobox", { name: /Photos.*laptop/ }).textContent).toBe("Aus");
});

it("draws only what fits the screen, and changes with it", async () => {
  slowApi();
  const turn = onScreen("phone");
  show();
  await openOthers();
  await screen.findByRole("combobox", { name: /Photos.*laptop/ });
  expect(screen.queryByRole("table")).toBeNull();
  turn("tablet");
  await screen.findByRole("table");
  expect(screen.queryByRole("combobox")).toBeNull();
});
