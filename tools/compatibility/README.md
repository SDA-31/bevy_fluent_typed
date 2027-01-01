# Exact Bevy compatibility checks

This maintainer-only Rust command creates disposable library/example workspaces,
pins the consumer's selected official Bevy packages to the requested release, then runs:

- Runtime tests, including named filesystem/in-memory asset sources, explicit
  reload and missing-module recovery, and actual text-detector ordering.
- [Generated consumer tests](../../tests/consumer), including multi-file filesystem watcher reloads.
- The [minimal application](../../examples/minimal) and both [live reload binaries](../../examples/live_reload).
  The fixture sets `default-language = "es"` to verify that `typed_resources`
  still starts in English and switches to Spanish.
- The [direct fluent-typed example](../../examples/fluent_typed) generates message
  methods and supplies its own Bevy provider. The check verifies the label in
  three languages. The runtime shares catalog types with `fluent_typed_codegen`.
  The build script uses `fluent-typed` directly.
- The standalone ICU resource example: Decimal and percentage formatters,
  EN/ES/RU/AR UI/world strings, exact ratio scaling and explicit rebinding after
  formatter-policy changes. ICU is an example dependency, not a runtime feature.
- Explicit-build Cargo rebuild probes: edits, added/deleted modules and locales,
  missing build.rs, validation failures/recovery, excluded-asset tracking
  and repeated unchanged checks. After an edit, upstream's watched staging files
  may cause one extra timestamp-settling rebuild; two subsequent checks must be
  fresh. This is a bounded known limitation, not permission for a rebuild loop.
- Target dependency isolation with proc-macro edges excluded: the app uses the shared
  runtime without the build-time generator or formatting tools.
- Build-only facade checks: no Bevy dependency or backend feature. Cargo artifacts
  from the real generated consumer must show separate `build`-only host and
  runtime feature sets, including on unchanged checks.
- A compile probe: generated `ResMut` is rejected on 0.19/0.20 and accepted by older ECS
  versions. The generated catalog API remains read-only on every backend.
- Runtime-only dependency isolation; on 0.19/0.20, rejected missing/conflicting backend selections.
- Legacy helper availability: generated consumers compile with helpers on 0.16/0.17 and
  imports fail on 0.18–0.20. Rustc dependency files verify the helper and its
  readiness adapter are compiled only for older backends, never newer or build-only.

No Python, shell-script runtime, game source or game assets are required. This
package is not a dependency of the library or example and is not published.
The `examples/asset_source` generated-resource example runs on all five versions,
including its loading/recovery tests and executable. Bevy 0.18 also runs the
multithreaded ECS tests. External consumers check passive catalog bounds,
future-proof enum matches and unused configuration results.
The runtime's virtual-source regression runs on every backend in this matrix.
The `examples/bsn` example is tested on 0.19/0.20 with native scene syntax for
each backend: inline typed constructors, late loading, locale changes, UI/world
labels, unload/reload, invalid-translation rejection/recovery, missing-formatter
errors and independent instance arguments.
Its common scene factory and headless file-backed executable run on both.
Scene packages must remain absent from the backend-only runtime graph.

Run these checks with Rust 1.97.1 or newer and Clippy installed for the selected
toolchain (`rustup component add clippy`). Prerelease backends are preserved
only in the `bevy-0.20.0-rc.1` and `bevy-0.20.0-rc.2` tags.

From the library repository, with a separate generator checkout:

```sh
cargo run --manifest-path tools/compatibility/Cargo.toml -- \
  --generator /absolute/path/to/fluent_typed_codegen \
  --target-dir /absolute/path/to/build-cache \
  0.16.1 0.17.0 0.18.0 0.19.0 0.20.0
```

In an enclosing workspace that lists this tool as a member:

```sh
cargo run -p bevy-fluent-compatibility -- \
  --generator crates/fluent_typed_codegen \
  --target-dir target/bevy-compatibility \
  0.16.1 0.17.0 0.18.0 0.19.0 0.20.0
```

Pass a generator 0.4.0 checkout. The tool patches the Git source in the
disposable workspace and verifies the resolved version and manifest path.
Add `--regional` to exercise a partial regional menu through the file loader,
embedded data and Bevy's `AssetServer`. CI uses the revision from the runtime's
`Cargo.lock` for both the package checks and the compatibility matrix.

The generator path is explicit; no sibling checkout convention is assumed.
Supply a generator checkout matching the runtime's generated API, including
constant manifests; the package version alone does not identify development
revisions. See the [local checkout setup](../../docs/build.md#work-on-local-checkouts).
The matrix verifies ordinary native-resource discovery and Deferred startup on
0.18–0.20. Public resource examples use native `add_systems`. Copied 0.16/0.17
fixtures adapt required-resource registrations to `LocalizationAppExt`, which is
compiled only on those older backends. One-time readers run once in Update;
they do not defer startup phases. The adapter validates each expected
registration before writing the copy. Original examples
and host/build feature isolation are unchanged. Native 0.18–0.20 fixtures never
import legacy helpers. The separate compile-fail probe verifies their absence.
The 0.16 backend starts at 0.16.1. The earlier 0.16.0 `bevy_color` package is
yanked and cannot be selected by a fresh exact-release fixture.
The 0.16.1 family pins `bevy_color` to 0.16.2 because that is the published
renderer's minimum; the other official packages remain pinned to 0.16.1.
Add `--offline` **after** `--` once the needed dependencies are cached. Each test
fixture has its own lockfile; the consuming workspace's lockfile is untouched.
Fixtures are copied once at the start of each release check. Re-run after edits.
The generated examples select their backend directly on the normal dependency
inside the fixture. They do not forward backend flags to the build-dependency.
Bevy pins live in a separate test-only package, leaving the tested library's
dependency requirements unchanged. Optional backend entries in a lockfile are
not evidence that those backends were compiled.
Release-family validation matches package names and versions together: metadata
from an inactive backend must not classify another version of an independently
released dependency as part of the selected engine release.

The tool prints each temporary fixture path and retains it, even on failure, for
inspection. `verified-metadata.json` records workspace-resolved packages,
`localization-live-reload-example-dependencies.txt` and `bevy_fluent_typed-dependencies.txt`
record the selected normal/build dependency trees, and
`immutability-probe.log` records the expected compiler outcome.
`legacy-api-probe.log` records the generated consumer result;
`legacy-modules-<features>.log` retains rustc source dependencies for the selected
backend and the build-only graph. Remove these
specific temporary directories yourself when the audit is no longer needed.
The optional shared target directory reuses build artifacts across runs.
Completed fixtures contain an intentional `immutable_probe` compile-fail binary
on 0.19/0.20; create a fresh fixture through this command when repeating the suite.

[MIT](LICENSE), independently of any consuming application.

The runtime is tested both with manifest support and as a backend-only byte
loader. The latter uses the generator's runtime types without its build tools,
the TOML parser or a bridge package. The consumer tests exercise external
languages with and without the parser.

## GitHub Actions

CI runs the complete matrix on pull requests, pushes to main,
tags and manual dispatches with the default `full` mode.
A feature-branch push without a PR does not run it.
Changes confined to the root changelog and commits marked `[skip ci]` still skip
push/PR checks. The matrix allows six concurrent jobs.

Before a release, choose `msrv` in **Actions → CI → Run workflow** on the
candidate branch, or run the following from a checkout of that branch.

```sh
gh workflow run ci.yml --ref "$(git branch --show-current)" -f mode=msrv
```

This mode runs one Linux job with the package's `rust-version` and committed
`Cargo.lock`. It checks the build facade separately, then runs
`cargo check --locked --all-targets` for each of the five Bevy backends with
`manifest` and `watch`. Each invocation selects one backend. Module diagnostics
are part of every backend.
All five share a target directory and a dependency cache. The full matrix
still tests exact Bevy releases and runs the examples on its usual schedule.

Downloaded crates and compiled dependencies use separate caches. Compiler identity,
engine version, platform, generator revision and dependency inputs distinguish
builds. After successful checks the workflow removes workspace artifacts with
`cargo clean --workspace` before saving dependencies. Updates to a PR can reuse
its cache. A new PR can restore caches from its base or default branch.
Tag builds only restore compiled dependencies. A cold run still compiles them.
