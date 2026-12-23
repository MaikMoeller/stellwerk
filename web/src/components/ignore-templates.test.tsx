import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { IgnoreTemplates } from "./ignore-templates";

const api = vi.hoisted(() => ({ protonPrefixes: vi.fn() }));
vi.mock("../backend", () => ({ api }));

const noRetry = () => new QueryClient({ defaultOptions: { queries: { retry: false } } });

const show = (lines: string[], onApply = vi.fn(), client = noRetry()) => {
  render(
    <QueryClientProvider client={client}>
      <IgnoreTemplates folderId="games" lines={lines} onApply={onApply} />
    </QueryClientProvider>,
  );
  return client;
};

/** Bis die Antwort des Hubs da ist; erst dann sagt ein fehlender Knopf etwas. */
const answered = (client: QueryClient) =>
  waitFor(() => expect(client.getQueryState(["proton-prefixes", "games"])?.status).toBe("success"));

describe("IgnoreTemplates", () => {
  afterEach(() => vi.clearAllMocks());

  it("offers the template for a prefix the hub found", async () => {
    api.protonPrefixes.mockResolvedValue(["prefix"]);
    const onApply = vi.fn();
    show(["*.log"], onApply);
    expect(await screen.findByText(/Proton-Prefix gefunden: prefix\//)).toBeTruthy();
    await userEvent.click(
      screen.getByRole("button", { name: "Vorlage „Spiel (Proton)“ übernehmen" }),
    );
    expect(onApply).toHaveBeenCalledWith(["/prefix", "*.log"]);
    expect(api.protonPrefixes).toHaveBeenCalledWith("games");
  });

  it("says so when the patterns already ignore the prefix", async () => {
    api.protonPrefixes.mockResolvedValue(["prefix"]);
    await answered(show(["/prefix"]));
    const row = within(await screen.findByRole("listitem", { name: "Spiel (Proton)" }));
    expect(row.getByText("Übernommen")).toBeTruthy();
    expect(row.queryByRole("button")).toBeNull();
  });

  it("can be chosen before the hub has a prefix, as in a new folder", async () => {
    api.protonPrefixes.mockResolvedValue([]);
    const onApply = vi.fn();
    show(["*.log"], onApply);
    await userEvent.click(
      await screen.findByRole("button", { name: "Vorlage „Spiel (Proton)“ übernehmen" }),
    );
    expect(onApply).toHaveBeenCalledWith(["prefix", "pfx", "*.log"]);
  });

  it("can be chosen when the hub cannot be asked", async () => {
    api.protonPrefixes.mockRejectedValue(new Error("offline"));
    show([]);
    expect(
      await screen.findByRole("button", { name: "Vorlage „Spiel (Proton)“ übernehmen" }),
    ).toBeTruthy();
  });

  it("adds another template behind the patterns already there", async () => {
    api.protonPrefixes.mockResolvedValue([]);
    const onApply = vi.fn();
    show(["!wichtig.tmp"], onApply);
    await userEvent.click(
      screen.getByRole("button", { name: "Vorlage „Temporäre Dateien“ übernehmen" }),
    );
    expect(onApply.mock.calls[0]?.[0].slice(0, 2)).toEqual(["!wichtig.tmp", "~$*"]);
  });

  it("does not claim to ignore every prefix when only the found one is ignored", async () => {
    api.protonPrefixes.mockResolvedValue(["Hades/prefix"]);
    show(["/Hades/prefix"]);
    const row = await screen.findByRole("listitem", { name: "Spiel (Proton)" });
    expect(row.textContent).toContain("Übernommen");
    expect(row.textContent).not.toContain("Alle Unterordner namens");
  });

  it("does not wait for further tries when the hub cannot be asked", async () => {
    api.protonPrefixes.mockRejectedValue(new Error("offline"));
    show([], vi.fn(), new QueryClient({ defaultOptions: { queries: { retry: 3 } } }));
    expect(
      await screen.findByRole("button", { name: "Vorlage „Spiel (Proton)“ übernehmen" }),
    ).toBeTruthy();
  });
});
