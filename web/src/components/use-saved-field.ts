import { useMutation, useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import { refresh } from "../backend/queries";

/**
 * A field saved on its own. It follows what is stored, also when someone else changes it, until
 * it is edited here; typed and taken back is no edit, but while saving it is: what is stored is
 * about to change then.
 */
export function useSavedField<T>(stored: T, send: (value: T) => Promise<unknown>) {
  /** `base`: what was stored when the edit began. */
  const [edit, setEdit] = useState<{ value: T; base: T }>();
  const queryClient = useQueryClient();
  const save = useMutation({
    mutationFn: send,
    onSuccess: async (_, sent) => {
      await refresh(queryClient);
      // What was typed meanwhile builds on what is stored now.
      setEdit((now) => (now && now.value !== sent ? { ...now, base: sent } : undefined));
    },
  });
  const active = edit && (save.isPending || edit.value !== edit.base) ? edit : undefined;
  return {
    value: active ? active.value : stored,
    edited: active !== undefined,
    set: (value: T) => setEdit({ value, base: active ? active.base : stored }),
    save,
  };
}
