import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { ProtonTemplate } from "./proton-template";

const api = vi.hoisted(() => ({ protonPrefixes: vi.fn() }));
vi.mock("../backend", () => ({ api }));

const show = (lines: string[], onApply = vi.fn()) => {
  const client = new QueryClient();
  render(
    <QueryClientProvider client={client}>
      <ProtonTemplate folderId="games" lines={lines} onApply={onApply} />
    </QueryClientProvider>,
  );
  return client;
};

/** Bis die Antwort des Hubs da ist; erst dann sagt ein fehlender Knopf etwas. */
const answered = (client: QueryClient) =>
  waitFor(() => expect(client.getQueryState(["proton-prefixes", "games"])?.status).toBe("success"));

describe("ProtonTemplate", () => {
  afterEach(() => vi.clearAllMocks());

  it("offers the template for a prefix the hub found", async () => {
    api.protonPrefixes.mockResolvedValue(["prefix"]);
    const onApply = vi.fn();
    show(["*.log"], onApply);
    expect(await screen.findByText(/Proton-Prefix gefunden: prefix\//)).toBeTruthy();
    await userEvent.click(screen.getByRole("button", { name: "Vorlage übernehmen" }));
    expect(onApply).toHaveBeenCalledWith([
      "!/prefix/drive_c/users/*/AppData/Local/*/Saved/SaveGames",
      "!/prefix/drive_c/users/*/Saved Games",
      "/prefix",
      "*.log",
    ]);
    expect(api.protonPrefixes).toHaveBeenCalledWith("games");
  });

  it("stays away when the patterns already ignore the prefix", async () => {
    api.protonPrefixes.mockResolvedValue(["prefix"]);
    await answered(show(["/prefix"]));
    expect(screen.queryByRole("button")).toBeNull();
  });

  it("stays away from a folder without a prefix", async () => {
    api.protonPrefixes.mockResolvedValue([]);
    await answered(show([]));
    expect(screen.queryByRole("button")).toBeNull();
  });
});
