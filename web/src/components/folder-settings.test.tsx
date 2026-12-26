import { QueryClient, QueryClientProvider, useQuery } from "@tanstack/react-query";
import { act, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import type { ReactNode } from "react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { ApiError, type FolderPatch } from "../api/types";
import { overviewQuery } from "../backend/queries";
import { demoApi } from "../demo/api";
import { DraftsProvider } from "./drafts";
import { FolderDevices } from "./folder-devices";
import { FolderSettings } from "./folder-settings";

const holder = vi.hoisted(() => ({ api: {} as Record<string, unknown> }));
vi.mock("../backend", () => ({ api: holder.api }));
vi.mock("@tanstack/react-router", async (load) => ({
  ...(await load<typeof import("@tanstack/react-router")>()),
  Link: ({ children }: { children: ReactNode }) => <span>{children}</span>,
  useNavigate: () => () => undefined,
  useRouter: () => ({ state: { location: { pathname: "/" } } }),
}));

// Two tabs with the same folder: what one does not change itself, it takes from the other.

const demo = { current: demoApi() };
const updateFolder = vi.fn();
beforeEach(() => {
  demo.current = demoApi();
  updateFolder.mockReset();
  updateFolder.mockImplementation((id: string, patch: FolderPatch) =>
    demo.current.updateFolder(id, patch),
  );
  Object.assign(holder.api, demo.current, { updateFolder });
});

function Page({ devices }: { devices: boolean }) {
  const { data: overview } = useQuery(overviewQuery);
  const folder = overview?.folders.find((f) => f.id === "projects");
  if (!overview || !folder) return null;
  return devices ? (
    <FolderDevices overview={overview} live={undefined} folder={folder} />
  ) : (
    <FolderSettings folder={folder} />
  );
}

async function show({ devices = false } = {}) {
  const client = new QueryClient();
  await demo.current.updateFolder("projects", { ignorePatterns: ["a", "b"] });
  render(
    <QueryClientProvider client={client}>
      <DraftsProvider>
        <Page devices={devices} />
      </DraftsProvider>
    </QueryClientProvider>,
  );
  await waitFor(() => expect(client.getQueryData(overviewQuery.queryKey)).toBeTruthy());
  const reload = () => act(() => client.invalidateQueries());
  return {
    reload,
    /** Saved in another tab, and this one heard of it. */
    elsewhere: async (patch: FolderPatch) => {
      await demo.current.updateFolder("projects", patch);
      await reload();
    },
  };
}

const text = () => screen.findByLabelText<HTMLTextAreaElement>(/Ein Muster pro Zeile/);
const name = () => screen.findByLabelText<HTMLInputElement>("Name des Ordners");
const savePatterns = () => screen.getByRole("button", { name: "Muster speichern" });
const stored = async () =>
  (await demo.current.overview()).folders.find((f) => f.id === "projects")?.ignorePatterns;

describe("the settings of a folder", () => {
  it("follow what is saved elsewhere, so nothing old is saved over it", async () => {
    const { elsewhere } = await show();
    await name();
    await elsewhere({
      label: "Neuer Name",
      ignorePatterns: ["a", "b", "c"],
      versioning: { type: "none" },
    });
    await waitFor(async () => expect((await name()).value).toBe("Neuer Name"));
    expect((await text()).value).toBe("a\nb\nc");
    expect(savePatterns()).toHaveProperty("disabled", true);
    expect(screen.getByRole("combobox", { name: /Frühere Stände/ }).textContent).toContain("Aus");
  });

  it("keep a name being typed when something else changes", async () => {
    const { elsewhere } = await show();
    await userEvent.type(await name(), " 2");
    const typed = (await name()).value;
    await elsewhere({ ignorePatterns: ["c"] });
    await waitFor(async () => expect((await text()).value).toBe("c"));
    expect((await name()).value).toBe(typed);
    await userEvent.click(screen.getByRole("button", { name: "Umbenennen" }));
    expect(await screen.findByText("Gespeichert.")).toHaveProperty("role", "status");
    expect(updateFolder).toHaveBeenCalledWith("projects", { label: typed });
  });
});

describe("typed and taken back", () => {
  it("is no edit: the name follows what is saved elsewhere", async () => {
    const { elsewhere } = await show();
    await userEvent.type(await name(), "x{Backspace}");
    await elsewhere({ label: "Neuer Name" });
    await waitFor(async () => expect((await name()).value).toBe("Neuer Name"));
  });

  it("is no edit: the patterns follow without a conflict", async () => {
    const { elsewhere } = await show();
    await userEvent.type(await text(), "\nx{Backspace}");
    expect((await text()).value).toBe("a\nb\n");
    await elsewhere({ ignorePatterns: ["new"] });
    await waitFor(async () => expect((await text()).value).toBe("new"));
    expect(screen.queryByRole("alert")).toBeNull();
  });

  it("stays while the change before it is being saved", async () => {
    await show();
    const before = (await name()).value;
    const waiting: (() => void)[] = [];
    updateFolder.mockImplementation(async (id: string, patch: FolderPatch) => {
      await new Promise<void>((done) => waiting.push(done));
      return demo.current.updateFolder(id, patch);
    });
    await userEvent.type(await name(), "x");
    await userEvent.click(screen.getByRole("button", { name: "Umbenennen" }));
    await userEvent.type(await name(), "{Backspace}");
    await userEvent.type(await text(), "\nx");
    await userEvent.click(savePatterns());
    await waitFor(() => expect(waiting).toHaveLength(2));
    await userEvent.type(await text(), "{Backspace}{Backspace}");
    await act(async () => {
      for (const answer of waiting) answer();
    });
    await waitFor(async () => expect(await stored()).toEqual(["a", "b", "x"]));
    await waitFor(() => expect(savePatterns()).toHaveProperty("disabled", false));
    expect((await text()).value).toBe("a\nb");
    expect((await name()).value).toBe(before);
    expect(screen.getByRole("button", { name: "Umbenennen" })).toHaveProperty("disabled", false);
  });
});

describe("while a change is being saved", () => {
  it("typing on in the patterns does not take the own change for someone else's", async () => {
    await show();
    const waiting: (() => void)[] = [];
    updateFolder.mockImplementation(async (id: string, patch: FolderPatch) => {
      await new Promise<void>((done) => waiting.push(done));
      return demo.current.updateFolder(id, patch);
    });
    await userEvent.type(await text(), "\nx");
    await userEvent.click(savePatterns());
    await waitFor(() => expect(waiting).toHaveLength(1));
    await userEvent.type(await text(), "\ny");
    // It showed only until the save was through, so every state in between counts.
    const seen: string[] = [];
    const watch = new MutationObserver(() => {
      const alert = screen.queryByRole("alert");
      if (alert) seen.push(alert.textContent ?? "");
    });
    watch.observe(document.body, { childList: true, subtree: true });
    await act(async () => waiting.shift()?.());
    await waitFor(() => expect(savePatterns()).toHaveProperty("disabled", false));
    watch.disconnect();
    expect(seen).toEqual([]);
    expect((await text()).value).toBe("a\nb\nx\ny");
  });

  it("nor does it when the change was stored, but the answer got lost", async () => {
    const { reload } = await show();
    const waiting: (() => void)[] = [];
    updateFolder.mockImplementation(async (id: string, patch: FolderPatch) => {
      await demo.current.updateFolder(id, patch);
      await new Promise<void>((done) => waiting.push(done));
      throw new ApiError(504, "gateway timeout");
    });
    await userEvent.type(await text(), "\nx");
    await userEvent.click(savePatterns());
    await waitFor(() => expect(waiting).toHaveLength(1));
    await userEvent.type(await text(), "\ny");
    await reload();
    await act(async () => waiting.shift()?.());
    await screen.findByText(/504/);
    await userEvent.type(await text(), "z");
    expect(screen.queryByRole("alert")).toBeNull();
    expect(savePatterns()).toHaveProperty("disabled", false);
  });

  it("a name that could not be saved stays when someone else saves another", async () => {
    const { elsewhere } = await show();
    updateFolder.mockRejectedValue(new ApiError(500, "boom"));
    await userEvent.type(await name(), " 2");
    const typed = (await name()).value;
    await userEvent.click(screen.getByRole("button", { name: "Umbenennen" }));
    await screen.findByRole("alert");
    await elsewhere({ label: "Neuer Name" });
    expect((await name()).value).toBe(typed);
  });

  it("a name saved elsewhere right after the own one holds", async () => {
    await show();
    updateFolder.mockImplementation(async (id: string, patch: FolderPatch) => {
      await demo.current.updateFolder(id, patch);
      await demo.current.updateFolder(id, { label: "Neuer Name" });
    });
    await userEvent.type(await name(), " 2");
    await userEvent.click(screen.getByRole("button", { name: "Umbenennen" }));
    await waitFor(async () => expect((await name()).value).toBe("Neuer Name"));
    expect(screen.getByRole("button", { name: "Umbenennen" })).toHaveProperty("disabled", true);
  });
});

describe("patterns changed elsewhere while a text is being edited", () => {
  async function conflict() {
    const page = await show();
    await userEvent.type(await text(), "\nmine");
    await page.elsewhere({ ignorePatterns: ["b", "theirs"] });
    const alert = await screen.findByRole("alert");
    expect(alert.textContent).toContain("Dort dazugekommen: theirs");
    expect(alert.textContent).toContain("Dort entfernt: a");
    expect(savePatterns()).toHaveProperty("disabled", true);
    return page;
  }

  it("show, and the new ones can be taken", async () => {
    await conflict();
    await userEvent.click(screen.getByRole("button", { name: "Neuen Stand laden" }));
    expect((await text()).value).toBe("b\ntheirs");
    expect(screen.queryByRole("alert")).toBeNull();
  });

  it("show, and the own text can be kept and saved", async () => {
    await conflict();
    await userEvent.click(screen.getByRole("button", { name: "Meinen Text behalten" }));
    expect(screen.queryByRole("alert")).toBeNull();
    await userEvent.click(savePatterns());
    await waitFor(async () => expect(await stored()).toEqual(["a", "b", "mine"]));
    expect(await screen.findByText("Gespeichert.")).toBeTruthy();
  });

  it("are not overwritten when this page has not heard of them yet", async () => {
    await show();
    await userEvent.type(await text(), "\nmine");
    await demo.current.updateFolder("projects", { ignorePatterns: ["theirs"] });
    await userEvent.click(savePatterns());
    expect((await screen.findByRole("alert")).textContent).toContain("theirs");
    expect(updateFolder).not.toHaveBeenCalled();
    expect(await stored()).toEqual(["theirs"]);
  });
});

it("read out why saving failed", async () => {
  await show();
  updateFolder.mockRejectedValue(new ApiError(500, "boom"));
  await userEvent.type(await text(), "\nmine");
  await userEvent.click(savePatterns());
  expect((await screen.findByRole("alert")).textContent).toContain("500");
});

describe("saving the devices of a folder", () => {
  const path = () => screen.findByLabelText("Pfad auf laptop");
  const save = () => userEvent.click(screen.getByRole("button", { name: "Speichern" }));

  it("says that it is saved and under way, until the next change", async () => {
    await show({ devices: true });
    await userEvent.type(await path(), "-neu");
    await save();
    const done = await screen.findByText("Gespeichert, wird an die Geräte übertragen.");
    expect(done).toHaveProperty("role", "status");
    await userEvent.type(await path(), "er");
    expect(screen.queryByText(/^Gespeichert/)).toBeNull();
  });

  it("does not wait for a phone without an agent, as the matrix does not", async () => {
    const overview = async () => {
      const now = await demo.current.overview();
      const devices = now.devices.map((d) => (d.managed ? d : { ...d, online: false }));
      return { ...now, devices };
    };
    Object.assign(holder.api, { overview });
    await show({ devices: true });
    await userEvent.click(await screen.findByRole("combobox", { name: "Modus für pixel-9" }));
    await userEvent.click(await screen.findByRole("option", { name: "Nur senden" }));
    await save();
    expect(await screen.findByText("Gespeichert, wird an die Geräte übertragen.")).toBeTruthy();
  });

  it("reads out why it failed, until it is discarded", async () => {
    await show({ devices: true });
    holder.api.applyShares = async () => {
      throw new ApiError(400, "path refused");
    };
    await userEvent.type(await path(), "-neu");
    await save();
    expect((await screen.findByRole("alert")).textContent).toBe("path refused");
    await userEvent.click(screen.getByRole("button", { name: "Verwerfen" }));
    expect(screen.queryByRole("alert")).toBeNull();
  });
});
