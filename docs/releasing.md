# Releasing KairoX

## Versions

[Semantic Versioning](https://semver.org/). Until 1.0, minor versions may
break compatibility. Planned line-up:

| Version | Content |
|---|---|
| `0.1.x` | Phase 0 foundations (developer previews) |
| `0.2.x` to `0.9.x` | Phase 1 and 2 milestones |
| `1.0.0` | Phase 2 gate: full KairosDB 1.3 parity |

Pre-releases use `-alpha.N`, `-beta.N`, `-rc.N` (e.g. `v0.2.0-rc.1`) and are
marked as pre-releases on GitHub automatically.

## Where planning lives on GitHub

| What | Where |
|---|---|
| Development plan | [docs/plan.md](plan.md) |
| Feature status | [docs/features.md](features.md) |
| Phases | GitHub **Milestones** (`Phase 0: Foundations` ... `Phase 4: Hardening`, `Connectors`) |
| Work items | GitHub **Issues**, labelled `phase-N` and `area:*` |
| Board | GitHub **Projects**: "KairoX Roadmap" |
| What changed | [CHANGELOG.md](../CHANGELOG.md) and GitHub **Releases** |

Milestones, labels, issues and the board are created from
`.github/planning/backlog.json` by:

```sh
gh auth login --scopes project        # once
node scripts/github/seed-planning.mjs # safe to re-run
```

## Cutting a release

1. Make sure `main` is green in CI.
2. Move the `[Unreleased]` items in `CHANGELOG.md` under a new heading
   `## [0.1.0] - YYYY-MM-DD` and add the compare link at the bottom.
3. Bump `version` in the root `Cargo.toml` (`[workspace.package]`) and
   `frontend/package.json`; run `cargo build` to refresh `Cargo.lock`.
4. Commit: `Release v0.1.0`.
5. Tag and push:
   ```sh
   git tag -a v0.1.0 -m "KairoX v0.1.0"
   git push origin v0.1.0
   ```
6. The [release workflow](../.github/workflows/release.yml) then:
   - checks the tag matches the Cargo version,
   - builds the UI and the `kairox` binary for `x86_64` and `aarch64` Linux,
   - packages `kairox-<version>-<target>.tar.gz` with the UI, default config,
     systemd unit and docs, plus SHA-256 checksums,
   - pushes the Docker image `ghcr.io/bisudw/kairox:<version>` (and `latest`
     for non-pre-releases),
   - creates the GitHub Release with that version's CHANGELOG section as notes.
7. Close the milestone if the release finishes a phase.
