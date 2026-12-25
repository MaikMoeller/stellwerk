import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { ApiError, type Folder } from "../api/types";
import { FolderRemove } from "./folder-remove";
import { NoticeProvider } from "./notice";

const api = vi.hoisted(() => ({ deleteFolder: vi.fn(), overview: vi.fn() }));
vi.mock("../backend", () => ({ api }));
const navigate = vi.hoisted(() => vi.fn());
const location = vi.hoisted(() => ({ pathname: "" }));
vi.mock("@tanstack/react-router", () => ({
  useNavigate: () => navigate,
  useRouter: () => ({ state: { location } }),
}));

const folder: Folder = {
  id: "fotos",
  label: "Fotos",
  syncthingFolderId: "st-fotos",
  versioning: { type: "staggered", max_age_days: 365 },
  ignorePatterns: [],
  createdAt: 0,
};

/** `leave`: the page goes, as with a live update without the folder; the messages stay. */
function show() {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  const app = (page: boolean) => (
    <QueryClientProvider client={client}>
      <NoticeProvider>{page && <FolderRemove folder={folder} />}</NoticeProvider>
    </QueryClientProvider>
  );
  const { rerender } = render(app(true));
  return { leave: () => rerender(app(false)) };
}

describe("FolderRemove", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    location.pathname = "/folders/fotos";
    api.deleteFolder.mockResolvedValue({ hubCopyDeleted: false });
    api.overview.mockResolvedValue({ folders: [] });
  });

  it("keeps the copy on the server unless asked", async () => {
    show();
    await userEvent.click(screen.getByRole("button", { name: "Entfernen …" }));
    expect(screen.getByRole("dialog", { name: "„Fotos“ entfernen?" })).toBeTruthy();
    expect(screen.getByRole("checkbox")).toHaveProperty("checked", false);
    await userEvent.click(screen.getByRole("button", { name: "Ordner entfernen" }));
    expect(api.deleteFolder).toHaveBeenCalledWith("fotos", false);
    await vi.waitFor(() => expect(navigate).toHaveBeenCalledWith({ to: "/folders" }));
  });

  it("deletes the copy with its versions when ticked", async () => {
    show();
    await userEvent.click(screen.getByRole("button", { name: "Entfernen …" }));
    await userEvent.click(screen.getByRole("checkbox", { name: /Kopie auf dem Server/ }));
    await userEvent.click(screen.getByRole("button", { name: "Ordner entfernen" }));
    expect(api.deleteFolder).toHaveBeenCalledWith("fotos", true);
  });

  const removeWithCopy = async () => {
    await userEvent.click(screen.getByRole("button", { name: "Entfernen …" }));
    await userEvent.click(screen.getByRole("checkbox"));
    await userEvent.click(screen.getByRole("button", { name: "Ordner entfernen" }));
  };

  it("says when the copy could not be deleted, until that is closed", async () => {
    show();
    await removeWithCopy();
    // The open dialog hides the page behind it from screen readers; in the app it goes with the page.
    const notice = await screen.findByRole("alert", { hidden: true });
    expect(notice.textContent).toMatch(/„Fotos“ ist entfernt, aber seine Kopie .* „Reste/);
    await userEvent.keyboard("{Escape}");
    await userEvent.click(screen.getByRole("button", { name: "Meldung schließen" }));
    expect(screen.queryByRole("alert")).toBeNull();
  });

  it("says nothing about a copy that is deleted or meant to stay", async () => {
    api.deleteFolder.mockResolvedValue({ hubCopyDeleted: true });
    show();
    await removeWithCopy();
    await vi.waitFor(() => expect(navigate).toHaveBeenCalled());
    expect(screen.queryByRole("alert", { hidden: true })).toBeNull();
  });

  it("leaves whoever has gone to another page meanwhile where they are", async () => {
    const waiting: (() => void)[] = [];
    api.deleteFolder.mockImplementation(async () => {
      await new Promise<void>((done) => waiting.push(done));
      return { hubCopyDeleted: false };
    });
    show();
    await removeWithCopy();
    location.pathname = "/devices";
    waiting.shift()?.();
    // The message comes with them.
    await screen.findByRole("alert", { hidden: true });
    await new Promise((done) => setTimeout(done, 50));
    expect(navigate).not.toHaveBeenCalled();
  });

  describe("when the answer fails", () => {
    /** The server answers with an error after `meanwhile`; `folders` is what it has then. */
    const fail = (folders: Folder[], meanwhile: () => void = () => undefined) => {
      api.overview.mockResolvedValue({ folders });
      api.deleteFolder.mockImplementation(async () => {
        await Promise.resolve();
        meanwhile();
        throw new ApiError(504, "gateway timeout");
      });
    };

    it("says that the copy may be left, when the folder is gone and this page with it", async () => {
      const page = show();
      fail([], page.leave);
      await removeWithCopy();
      const notice = await screen.findByRole("alert", { hidden: true });
      expect(notice.textContent).toMatch(/„Fotos“ ist entfernt, aber .* nicht gemeldet.*„Reste/);
    });

    it("goes to the folders without a word about a copy that was meant to stay", async () => {
      fail([]);
      show();
      await userEvent.click(screen.getByRole("button", { name: "Entfernen …" }));
      await userEvent.click(screen.getByRole("button", { name: "Ordner entfernen" }));
      await vi.waitFor(() => expect(navigate).toHaveBeenCalledWith({ to: "/folders" }));
      expect(screen.queryByText(/nicht gemeldet/)).toBeNull();
    });

    it("tells whoever has left the page that the folder is still there", async () => {
      const page = show();
      fail([folder], page.leave);
      await removeWithCopy();
      const notice = await screen.findByRole("alert", { hidden: true });
      expect(notice.textContent).toMatch(/„Fotos“ ließ sich nicht entfernen/);
    });

    it("says so on the page when the dialog was closed while waiting", async () => {
      api.overview.mockResolvedValue({ folders: [folder] });
      const waiting: (() => void)[] = [];
      api.deleteFolder.mockImplementation(async () => {
        await new Promise<void>((done) => waiting.push(done));
        throw new ApiError(500, "boom");
      });
      show();
      await removeWithCopy();
      await userEvent.keyboard("{Escape}");
      waiting.shift()?.();
      expect((await screen.findByRole("alert")).textContent).toMatch(
        /„Fotos“ ließ sich nicht entfernen/,
      );
    });

    it("says it once, in the dialog, while that is open", async () => {
      fail([folder]);
      show();
      await removeWithCopy();
      await screen.findByRole("alert");
      await new Promise((done) => setTimeout(done, 50));
      expect(screen.getAllByRole("alert", { hidden: true })).toHaveLength(1);
      expect(navigate).not.toHaveBeenCalled();
    });
  });

  it("removes nothing when cancelled, and forgets the tick", async () => {
    show();
    await userEvent.click(screen.getByRole("button", { name: "Entfernen …" }));
    await userEvent.click(screen.getByRole("checkbox"));
    await userEvent.click(screen.getByRole("button", { name: "Abbrechen" }));
    expect(api.deleteFolder).not.toHaveBeenCalled();
    await userEvent.click(screen.getByRole("button", { name: "Entfernen …" }));
    expect(screen.getByRole("checkbox")).toHaveProperty("checked", false);
  });
});
