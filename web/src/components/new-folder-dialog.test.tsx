import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, it, vi } from "vitest";
import { ApiError } from "../api/types";
import { demoApi } from "../demo/api";
import { NewFolderDialog } from "./new-folder-dialog";

const holder = vi.hoisted(() => ({ api: {} as Record<string, unknown> }));
vi.mock("../backend", () => ({ api: holder.api }));

it("keeps one folder when the path was refused", async () => {
  const demo = demoApi();
  Object.assign(holder.api, demo, {
    createFolder: vi.fn(demo.createFolder),
    applyShares: vi
      .fn(demo.applyShares)
      .mockRejectedValueOnce(new ApiError(400, "would share a directory")),
  });
  const client = new QueryClient();
  client.setQueryData(["overview"], await demo.overview());
  render(
    <QueryClientProvider client={client}>
      <NewFolderDialog />
    </QueryClientProvider>,
  );
  await userEvent.click(screen.getByRole("button", { name: "Neuer Ordner" }));
  await userEvent.type(screen.getByLabelText("Name"), "Neu");
  await userEvent.click(screen.getByRole("button", { name: "Anlegen" }));
  await screen.findByText(/would share a directory/);
  await userEvent.click(screen.getByRole("button", { name: "Anlegen" }));
  await vi.waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  expect(holder.api.createFolder).toHaveBeenCalledTimes(1);
  expect(holder.api.applyShares).toHaveBeenCalledTimes(2);
});
