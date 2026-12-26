import { render, screen } from "@testing-library/react";
import { expect, it } from "vitest";
import type { Overview } from "../api/types";
import { demoState } from "../demo/fixtures";
import { isSetUp, StartCard } from "./start-card";

const demo = demoState(1_000_000);
const overview = (part: Partial<Overview>): Overview => ({
  version: "0.1.0",
  revision: 1,
  hub: { syncthingId: "HUB", address: "tcp://hub:22001", freeBytes: null },
  devices: [],
  folders: [],
  shares: [],
  ...part,
});
const show = (part: Partial<Overview>) =>
  render(<StartCard overview={overview(part)} onPair={() => {}} onNewFolder={() => {}} />);

it("starts with pairing a device", () => {
  show({});
  expect(screen.getByRole("button", { name: "Gerät koppeln" })).toBeTruthy();
  expect(screen.queryByRole("button", { name: "Neuer Ordner" })).toBeNull();
});

it("ticks off the device and goes on with a folder", () => {
  show({ devices: demo.devices });
  expect(screen.getByRole("img", { name: "Erledigt" })).toBeTruthy();
  expect(screen.queryByRole("button", { name: "Gerät koppeln" })).toBeNull();
  expect(screen.getByRole("button", { name: "Neuer Ordner" })).toBeTruthy();
});

it("is there until a folder is on a device", () => {
  const { devices, folders, shares } = demo;
  expect(isSetUp(overview({ devices, folders }))).toBe(false);
  expect(isSetUp(overview({ devices, folders, shares }))).toBe(true);
});
