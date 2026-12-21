import type { Device, PendingPhone } from "../api/types";

// The demo's phones with Syncthing-Fork and no agent. Times are relative to `now`.

/** A phone that sends its camera to Photos; the invitation to Documents waits in the app. */
export const demoPhone = (now: number): Device => ({
  id: "pixel",
  name: "pixel-9",
  kind: "phone",
  os: "android",
  syncthingId: "P56IOI7-MZJNU2Y-IQGDREY-DM2MGTI-MGL3BXN-PQ6W5BM-TBBZ4TJ-XZWICQ2",
  agentVersion: "",
  syncthingVersion: "v2.2.0",
  approved: true,
  createdAt: now - 6 * 24 * 60 * 60,
  lastSeen: now,
  appliedRev: null,
  online: true,
  onlineSince: now - 25 * 60,
  fingerprint: "P56IOI7-MZJNU2Y",
  managed: false,
});

/** A phone that scanned the server's QR code and waits to be accepted. */
export const demoPending = (now: number): PendingPhone[] => [
  {
    syncthingId: "MFZWI3D-BONSGYC-YLTMRWG-C43ENR5-QXGZDMM-FZWI3DP-BONSGYY-LTMRWAD",
    name: "Galaxy S25",
    address: "192.168.1.42:51820",
    since: now - 25,
  },
];
