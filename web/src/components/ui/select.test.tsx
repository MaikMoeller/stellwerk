import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { describe, expect, it, vi } from "vitest";
import { Select } from "./select";

function Device({ onPick }: { onPick: (value: string) => void }) {
  const [value, setValue] = useState("laptop");
  return (
    <Select
      aria-label="Gerät"
      value={value}
      onValueChange={(next) => {
        setValue(next);
        onPick(next);
      }}
      options={[
        { value: "laptop", label: "laptop" },
        { value: "", label: "Nur Server" },
      ]}
    />
  );
}

const open = async () => {
  screen.getByRole("combobox").focus();
  await userEvent.keyboard("{Enter}");
};

describe("Select", () => {
  it("is named by its label, then by what it shows", () => {
    render(<Device onPick={() => undefined} />);
    // jsdom's name computation leaves out the shown value that browsers add ("Gerät laptop",
    // checked in e2e/tests/handy.spec.ts); the reference to it is checked here.
    const box = screen.getByRole("combobox", { name: /^Gerät/ });
    const [label, self] = box.getAttribute("aria-labelledby")?.split(" ") ?? [];
    expect(label && document.getElementById(label)?.textContent).toBe("Gerät");
    expect(self).toBe(box.id);
    expect(box.textContent).toBe("laptop");
  });

  it("marks the chosen entry and passes on the empty value as a choice", async () => {
    const onPick = vi.fn();
    render(<Device onPick={onPick} />);
    await open();
    expect(screen.getByRole("option", { name: "laptop" }).getAttribute("aria-selected")).toBe(
      "true",
    );
    await userEvent.click(screen.getByRole("option", { name: "Nur Server" }));
    expect(onPick).toHaveBeenCalledWith("");
    expect(screen.getByRole("combobox").textContent).toBe("Nur Server");
  });
});
