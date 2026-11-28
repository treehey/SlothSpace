## Summary

<!-- What changed, and why is this the smallest useful change? -->

## User impact

<!-- Describe the visible behavior. Add before/after screenshots for UI work. -->

## Safety and privacy

- [ ] No filesystem, registry, privilege, telemetry, or destructive-operation impact
- [ ] Impact exists and is explained below, including safeguards and recovery behavior

<!-- Never include private paths, file names, or unsanitized logs. -->

## Verification

- [ ] `pnpm lint`
- [ ] `pnpm typecheck`
- [ ] `pnpm test`
- [ ] `cargo fmt --all --check`
- [ ] `cargo clippy --workspace --all-targets --all-features -- -D warnings`
- [ ] `cargo test --workspace --all-targets`
- [ ] Keyboard, reduced-motion, light-theme, and dark-theme checks where applicable

## Related issues

<!-- Closes #123 -->
