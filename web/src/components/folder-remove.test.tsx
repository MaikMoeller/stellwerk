import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { Folder } from "../api/types";
import { FolderRemove } from "./folder-remove";

const api = vi.hoisted(() => ({ deleteFolder: vi.fn() }));
vi.mock("../backend", () => ({ api }));
const navigate = vi.hoisted(() => vi.fn());
vi.mock("@tanstack/react-router", () => ({ useNavigate: () => navigate }));

const folder: Folder = {
  id: "fotos",
  label: "Fotos",
  syncthingFolderId: "st-fotos",
  versioning: { type: "staggered", max_age_days: 365 },
  ignorePatterns: [],
  createdAt: 0,
};

const show = () =>
  render(
    <QueryClientProvider client={new QueryClient()}>
      <FolderRemove folder={folder} />
    </QueryClientProvider>,
  );

describe("FolderRemove", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    api.deleteFolder.mockResolvedValue(undefined);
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
