import { render } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { RouteError } from "./route-error";

const router = { invalidate: vi.fn(async () => undefined) };
vi.mock("@tanstack/react-router", () => ({ useRouter: () => router, Link: () => null }));

afterEach(() => vi.useRealTimers());

it("tries to load the page again until it is left", () => {
  vi.useFakeTimers();
  const { unmount } = render(
    <RouteError error={new TypeError("Failed to fetch")} reset={() => undefined} />,
  );
  vi.advanceTimersByTime(11_000);
  expect(router.invalidate).toHaveBeenCalledTimes(2);
  unmount();
  vi.advanceTimersByTime(11_000);
  expect(router.invalidate).toHaveBeenCalledTimes(2);
});
