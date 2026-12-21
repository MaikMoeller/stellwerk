import { render, screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { SignCell } from "./sign";

describe("a cell of the tree", () => {
  it("does not claim the server's version when it is empty: the file may be on the device only", () => {
    render(
      <table>
        <tbody>
          <tr>
            <SignCell sign="gone" />
            <SignCell sign={undefined} />
          </tr>
        </tbody>
      </table>,
    );
    expect(screen.getAllByRole("cell").map((cell) => cell.textContent?.trim())).toEqual([
      "fehlt",
      "nichts zu melden",
    ]);
  });
});
