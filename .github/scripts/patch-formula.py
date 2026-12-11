#!/usr/bin/env python3
"""Add the service block and caveats in .github/homebrew/extras.rb to a dist-generated formula.

dist has no setting for either, so the publish-homebrew workflow runs this on the
formula before pushing it to the tap. Usage: patch-formula.py <formula.rb> <extras.rb>
"""
import sys


def patch(formula: str, extras: str) -> str:
    if "def caveats" in formula or "service do" in formula:
        sys.exit("formula already has caveats or a service block; dist's output changed, check it by hand")
    lines = formula.rstrip("\n").split("\n")
    if lines[-1] != "end" or not lines[0].startswith("class "):
        sys.exit("formula doesn't look like a dist-generated class ending in 'end'")
    body = ["  " + line if line else "" for line in extras.rstrip("\n").split("\n")]
    return "\n".join(lines[:-1] + [""] + body + ["end"]) + "\n"


if __name__ == "__main__":
    formula_path, extras_path = sys.argv[1], sys.argv[2]
    with open(formula_path) as f:
        formula = f.read()
    with open(extras_path) as f:
        extras = f.read()
    with open(formula_path, "w") as f:
        f.write(patch(formula, extras))
