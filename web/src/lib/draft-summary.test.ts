import { expect, it } from "vitest";
import type { ShareChange } from "../api/types";
import { demoLive, demoState } from "../demo/fixtures";
import { draftSummary } from "./draft-summary";

const overview = {
  ...demoState(1_000_000),
  version: "0.1.8",
  hub: { syncthingId: "HUB", address: "tcp://hub:22001", freeBytes: null },
};
const said = (change: ShareChange) =>
  draftSummary(overview, demoLive(1_000_000), [change]).map((line) => line.text);

it("names the space a new folder needs on the device", () => {
  expect(said({ folderId: "photos", deviceId: "laptop", mode: "receiveOnly" })).toEqual([
    "Photos kommt neu auf laptop und braucht dort 412 GB.",
  ]);
});

it("names no size for a device that only sends", () => {
  expect(said({ folderId: "photos", deviceId: "laptop", mode: "sendOnly" })).toEqual([
    "Photos kommt neu auf laptop.",
  ]);
});

it("says that files stay when a folder is switched off", () => {
  expect(said({ folderId: "music", deviceId: "laptop", mode: null })).toEqual([
    "Music wird auf laptop nicht mehr synchronisiert. Die Dateien dort bleiben.",
  ]);
});

it("names the old and the new mode", () => {
  expect(said({ folderId: "music", deviceId: "laptop", mode: "sendReceive" })).toEqual([
    "Music auf laptop: Empfangen → Beides.",
  ]);
});
