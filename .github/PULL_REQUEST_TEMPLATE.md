## Problem

<!-- Current behavior in plain language, naming the UI path, command, endpoint, or package and a concrete example. -->

To reproduce:

1. <!-- Step that sets up the case. -->
2. <!-- Step that triggers the behavior. -->
3. <!-- Step that observes it. -->

**Actual:** <!-- what happens. --> **Expected:** <!-- what should happen. -->

## Change

<!-- What changed and why, in prose. Describe the behavior and design decisions, not a file-by-file inventory. -->

## Surfaces

- <!-- Surface: done, none needed, or not affected, with a reason. -->

## Scope

<!-- Feature or bug fix; linked issue or no linked issue; what is intentionally out of scope. -->

## Verification

- `cargo fmt --check` — <!-- result. -->
- `cargo clippy --all-targets --locked -- -D warnings` — <!-- result. -->
- `cargo test --all-targets --locked` — <!-- result. -->
- Not checked: <!-- what was not verified and why. -->
- Tests kept: <!-- whether new tests were kept and why, or none and what covers it. -->

Created with <model> in <harness>.
