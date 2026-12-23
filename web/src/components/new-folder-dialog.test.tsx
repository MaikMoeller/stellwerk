import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, it, vi } from "vitest";
import { type Api, ApiError } from "../api/types";
import { demoApi } from "../demo/api";
import { NewFolderDialog } from "./new-folder-dialog";

const holder = vi.hoisted(() => ({ api: {} as Record<string, unknown> }));
vi.mock("../backend", () => ({ api: holder.api }));

/** The dialog, open, on a demo whose calls `patch` can watch or refuse. */
const openDialog = async (patch: (demo: Api) => Partial<Api>) => {
  const demo = demoApi();
  Object.assign(holder.api, demo, patch(demo));
  const client = new QueryClient();
  client.setQueryData(["overview"], await demo.overview());
  render(
    <QueryClientProvider client={client}>
      <NewFolderDialog />
    </QueryClientProvider>,
  );
  await userEvent.click(screen.getByRole("button", { name: "Neuer Ordner" }));
};

it("keeps one folder when the path was refused", async () => {
  await openDialog((demo) => ({
    createFolder: vi.fn(demo.createFolder),
    applyShares: vi
      .fn(demo.applyShares)
      .mockRejectedValueOnce(new ApiError(400, "would share a directory")),
  }));
  await userEvent.type(screen.getByLabelText("Name"), "Neu");
  await userEvent.click(screen.getByRole("button", { name: "Anlegen" }));
  await screen.findByText(/would share a directory/);
  await userEvent.click(screen.getByRole("button", { name: "Anlegen" }));
  await vi.waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  expect(holder.api.createFolder).toHaveBeenCalledTimes(1);
  expect(holder.api.applyShares).toHaveBeenCalledTimes(2);
});

it("ignores the Proton prefix before a device gets the folder", async () => {
  const calls: string[] = [];
  await openDialog((demo) => ({
    updateFolder: vi.fn(async (id, patch) => {
      calls.push(`ignore ${patch.ignorePatterns?.join(" ")}`);
      await demo.updateFolder(id, patch);
    }),
    applyShares: vi.fn(async (changes) => {
      calls.push("share");
      return demo.applyShares(changes);
    }),
  }));
  await userEvent.type(screen.getByLabelText("Name"), "Hades");
  await userEvent.click(screen.getByRole("checkbox", { name: /^Entwicklung/ }));
  await userEvent.click(screen.getByRole("checkbox", { name: /^Spiel \(Proton\)/ }));
  await userEvent.click(screen.getByRole("checkbox", { name: /^Entwicklung/ }));
  await userEvent.click(screen.getByRole("button", { name: "Anlegen" }));
  await vi.waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  expect(calls).toEqual(["ignore prefix pfx", "share"]);
});

it("sets no patterns without a template", async () => {
  await openDialog((demo) => ({ updateFolder: vi.fn(demo.updateFolder) }));
  await userEvent.type(screen.getByLabelText("Name"), "Fotos");
  await userEvent.click(screen.getByRole("button", { name: "Anlegen" }));
  await vi.waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  expect(holder.api.updateFolder).not.toHaveBeenCalled();
});
