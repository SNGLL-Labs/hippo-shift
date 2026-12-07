import { render, screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";

import { Badge, Button, Progress } from "./ui";

describe("ui primitives", () => {
  it("renders a button with its label", () => {
    render(<Button>Run analysis</Button>);
    expect(screen.getByRole("button", { name: "Run analysis" })).toBeInTheDocument();
  });

  it("disables a busy button", () => {
    render(<Button busy>Convert</Button>);
    expect(screen.getByRole("button", { name: "Convert" })).toBeDisabled();
  });

  it("exposes progress semantics", () => {
    render(<Progress value={42} />);
    const bar = screen.getByRole("progressbar");
    expect(bar).toHaveAttribute("aria-valuenow", "42");
  });

  it("renders a badge", () => {
    render(<Badge tone="ok">installed</Badge>);
    expect(screen.getByText("installed")).toBeInTheDocument();
  });
});
