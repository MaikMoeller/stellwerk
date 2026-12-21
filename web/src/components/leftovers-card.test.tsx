import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { LeftoversCard } from "./leftovers-card";

const api = vi.hoisted(() => ({ leftovers: vi.fn(), deleteLeftover: vi.fn() }));
vi.mock("../backend", () => ({ api }));

const show = () =>
  render(
    <QueryClientProvider client={new QueryClient()}>
      <LeftoversCard />
    </QueryClientProvider>,
  );

describe("LeftoversCard", () => {
  afterEach(() => vi.restoreAllMocks());

  it("shows nothing while there are no leftovers", async () => {
    api.leftovers.mockResolvedValue([]);
    const { container } = show();
    await vi.waitFor(() => expect(api.leftovers).toHaveBeenCalled());
    expect(container.textContent).toBe("");
  });

  it("lists each leftover with its size and deletes it only on yes", async () => {
    api.leftovers.mockResolvedValue([{ name: "games-7k2m9", bytes: 3_400_000_000 }]);
    api.deleteLeftover.mockResolvedValue(undefined);
    const confirm = vi
      .spyOn(window, "confirm")
      .mockReturnValueOnce(false)
      .mockReturnValueOnce(true);
    show();
    expect(await screen.findByText("games-7k2m9")).toBeTruthy();
    expect(screen.getByText("3,4 GB")).toBeTruthy();
    const remove = screen.getByRole("button", { name: "games-7k2m9 löschen" });
    await userEvent.click(remove);
    expect(confirm).toHaveBeenLastCalledWith(expect.stringContaining("3,4 GB"));
    expect(api.deleteLeftover).not.toHaveBeenCalled();
    await userEvent.click(remove);
    expect(api.deleteLeftover).toHaveBeenCalledWith("games-7k2m9");
  });
});
