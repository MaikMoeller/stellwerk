import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, it, vi } from "vitest";
import { ApiError } from "../api/types";
import { demoApi } from "../demo/api";
import { PhoneSetup } from "./phone-setup";

const holder = vi.hoisted(() => ({ api: {} as Record<string, unknown> }));
vi.mock("../backend", () => ({ api: holder.api }));

it("creates one camera folder although sharing it failed at first", async () => {
  const demo = demoApi();
  Object.assign(holder.api, demo, {
    createFolder: vi.fn(demo.createFolder),
    applyShares: vi.fn(demo.applyShares).mockRejectedValueOnce(new ApiError(502, "Bad Gateway")),
  });
  const phone = (await demo.overview()).devices.find((d) => !d.managed);
  if (!phone) throw new Error("the demo has no phone");
  render(
    <QueryClientProvider client={new QueryClient()}>
      <PhoneSetup device={phone} onDone={() => undefined} />
    </QueryClientProvider>,
  );
  const save = () => screen.getByRole("button", { name: /einrichten/i });
  await userEvent.click(save());
  await screen.findByText(/502/);
  await userEvent.click(save());
  await vi.waitFor(() => expect(holder.api.applyShares).toHaveBeenCalledTimes(2));
  expect(holder.api.createFolder).toHaveBeenCalledTimes(1);
});

it("gives the camera folder a number when an earlier phone left one of that name", async () => {
  const demo = demoApi();
  Object.assign(holder.api, demo, { createFolder: vi.fn(demo.createFolder) });
  const phone = (await demo.overview()).devices.find((d) => !d.managed);
  if (!phone) throw new Error("the demo has no phone");
  await demo.createFolder(`Kamera ${phone.name}`);
  render(
    <QueryClientProvider client={new QueryClient()}>
      <PhoneSetup device={phone} onDone={() => undefined} />
    </QueryClientProvider>,
  );
  await screen.findByText(new RegExp(`Kamera ${phone.name} 2`));
  await userEvent.click(screen.getByRole("button", { name: /einrichten/i }));
  await vi.waitFor(() =>
    expect(holder.api.createFolder).toHaveBeenCalledWith(`Kamera ${phone.name} 2`),
  );
});
