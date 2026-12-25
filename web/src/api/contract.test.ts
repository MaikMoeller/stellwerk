import { expect, it } from "vitest";
import { z } from "zod";
import { conflictContentSchema, fileVersionsSchema, versionContentSchema } from "./content-types";
import contract from "./contract.json";
import {
  apiTokenSchema,
  createdTokenSchema,
  directorySchema,
  enrollmentSchema,
  enrollmentStatusSchema,
  eventSchema,
  leftoversSchema,
  overviewSchema,
  removedSchema,
  revertedSchema,
  revisionSchema,
  sessionSchema,
  uiMessageSchema,
  whySchema,
} from "./types";

// The server writes contract.json from its own types (crates/zentrale/src/api/contract_tests.rs).
const schemas = {
  session: sessionSchema,
  overview: overviewSchema,
  revision: revisionSchema,
  message: uiMessageSchema,
  why: whySchema,
  removed: removedSchema,
  reverted: revertedSchema,
  events: z.array(eventSchema),
  tokens: z.array(apiTokenSchema),
  createdToken: createdTokenSchema,
  enrollment: enrollmentSchema,
  enrollmentStatus: enrollmentStatusSchema,
  leftovers: leftoversSchema,
  conflictContent: conflictContentSchema,
  versions: z.array(fileVersionsSchema),
  versionContent: versionContentSchema,
  directory: directorySchema,
} satisfies Record<keyof typeof contract, z.ZodType>;

// Equal, not only accepted: Zod drops a field it does not know, and that is one the UI misses.
it.each(Object.entries(schemas))("reads all of the server's answer: %s", (name, schema) => {
  const answer = contract[name as keyof typeof contract];
  expect(schema.parse(answer)).toEqual(answer);
});
