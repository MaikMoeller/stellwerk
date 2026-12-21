import { type Api, ApiError, type Device } from "../api/types";
import { nowSeconds } from "../lib/format";
import { idStart } from "../lib/phones";
import type { DemoState } from "./fixtures";

/** Syncthing's device ID alphabet: base32 without padding, in blocks of seven (lib/protocol). */
const DEVICE_ID = /^[A-Z2-7]{7}(-[A-Z2-7]{7}){7}$/;

/** As the hub's `/rest/svc/deviceid` does: case, spaces and dashes don't matter. */
function canonical(text: string): string | undefined {
  const plain = text.toUpperCase().replace(/[\s-]/g, "");
  const id = plain.match(/.{1,7}/g)?.join("-") ?? "";
  return DEVICE_ID.test(id) ? id : undefined;
}

/**
 * Phones without an agent in the demo: accepting a knock or a typed ID adds a connected phone;
 * dismissing forgets the knock. The check digits are not verified, the format is.
 */
export function demoPhoneApi(
  current: () => DemoState,
  set: (state: DemoState) => void,
  bump: () => void,
): Pick<Api, "addPhone" | "dismissPhone"> {
  return {
    addPhone: async (text, name) => {
      const syncthingId = canonical(text);
      if (!syncthingId) throw new ApiError(400, "not a Syncthing device ID");
      const state = current();
      if (state.devices.some((d) => d.syncthingId === syncthingId)) {
        throw new ApiError(400, "this Syncthing device ID already belongs to another device");
      }
      const knock = state.pending.find((p) => p.syncthingId === syncthingId);
      const device: Device = {
        id: `phone-${state.devices.length}`,
        name: name?.trim() || knock?.name || "Android",
        kind: "phone",
        os: "android",
        syncthingId,
        agentVersion: "",
        syncthingVersion: "",
        approved: true,
        createdAt: nowSeconds(),
        lastSeen: nowSeconds(),
        appliedRev: null,
        online: true,
        onlineSince: nowSeconds(),
        fingerprint: idStart(syncthingId),
        managed: false,
      };
      set({
        ...state,
        devices: [...state.devices, device],
        pending: state.pending.filter((p) => p !== knock),
      });
      bump();
      return structuredClone(device);
    },
    dismissPhone: async (syncthingId) => {
      const state = current();
      set({ ...state, pending: state.pending.filter((p) => p.syncthingId !== syncthingId) });
    },
  };
}
