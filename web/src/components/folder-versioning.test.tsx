import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { Folder } from "../api/types";
import { FolderVersioning, keepLabel } from "./folder-versioning";

const api = vi.hoisted(() => ({ updateFolder: vi.fn() }));
vi.mock("../backend", () => ({ api }));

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
      <FolderVersioning folder={folder} />
    </QueryClientProvider>,
  );

const choose = async (label: string) => {
  // Our select (ui/select.tsx) opens its list from the keyboard, as in the browser.
  screen.getByRole("combobox", { name: /Frühere Stände/ }).focus();
  await userEvent.keyboard("{Enter}");
  await userEvent.click(screen.getByRole("option", { name: label }));
  await userEvent.click(screen.getByRole("button", { name: "Speichern" }));
};

describe("FolderVersioning", () => {
  afterEach(() => vi.restoreAllMocks());

  it("names durations in days and years", () => {
    expect(keepLabel(0)).toBe("Aus");
    expect(keepLabel(1)).toBe("1 Tag");
    expect(keepLabel(30)).toBe("30 Tage");
    expect(keepLabel(365)).toBe("1 Jahr");
    expect(keepLabel(1095)).toBe("3 Jahre");
  });

  it("keeps versions longer without asking", async () => {
    const confirm = vi.spyOn(window, "confirm");
    api.updateFolder.mockResolvedValue(undefined);
    show();
    expect(screen.getByRole("button", { name: "Speichern" })).toHaveProperty("disabled", true);
    await choose("3 Jahre");
    expect(confirm).not.toHaveBeenCalled();
    expect(api.updateFolder).toHaveBeenCalledWith("fotos", {
      versioning: { type: "staggered", max_age_days: 1095 },
    });
  });

  it("asks before keeping them shorter and saves only on yes", async () => {
    const confirm = vi
      .spyOn(window, "confirm")
      .mockReturnValueOnce(false)
      .mockReturnValueOnce(true);
    api.updateFolder.mockResolvedValue(undefined);
    show();
    await choose("30 Tage");
    expect(confirm).toHaveBeenLastCalledWith(expect.stringContaining("nur noch 30 Tage"));
    expect(api.updateFolder).not.toHaveBeenCalled();
    await userEvent.click(screen.getByRole("button", { name: "Speichern" }));
    expect(api.updateFolder).toHaveBeenCalledWith("fotos", {
      versioning: { type: "staggered", max_age_days: 30 },
    });
  });

  it("warns before turning versions off", async () => {
    const confirm = vi.spyOn(window, "confirm").mockReturnValue(true);
    api.updateFolder.mockResolvedValue(undefined);
    show();
    await choose("Aus");
    expect(confirm).toHaveBeenCalledWith(expect.stringContaining("ausschalten"));
    expect(api.updateFolder).toHaveBeenCalledWith("fotos", { versioning: { type: "none" } });
  });
});
