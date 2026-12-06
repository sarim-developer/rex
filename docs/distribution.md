# Self-contained REX distribution

The CLI embeds a versioned framework source SDK plus the multipage starter. `rex new NAME` creates `vendor/rex` inside the new application and uses relative path dependencies there. The generated application has an independent Cargo workspace and explicitly excludes the SDK's separate workspace. Each SDK package explicitly identifies that SDK workspace. No dependency points into the original REX checkout or the machine which compiled the CLI.

Commit the generated Cargo.toml, Cargo.lock (after first dependency resolution), application source and vendor/rex with your application. The SDK is source, not a generated cache. It can be edited/versioned with the project. Cargo still downloads ordinary third-party dependencies on first use unless already cached; Trunk/wasm-bindgen and the WASM target are build tools checked by doctor. Project generation itself works with an empty PATH.

## Versioned artifacts

From the framework source distribution:

```sh
python3 scripts/package-sdk.py --check
python3 scripts/release.py --output /absolute/path/to/a-new-release-directory
```

The release command builds the locked optimized CLI and creates:

- `rex-VERSION-SYSTEM-ARCH.tar.gz`: the host `rex` executable with embedded SDK/starter.
- `rex-VERSION-source.tar.gz`: source workspace, lockfile, CLI assets, documentation, examples, tests, scripts and deployment recipes.
- `SHA256SUMS`: SHA-256 checksums for both archives.
- `release.json`: artifact version/platform metadata.

Extract the binary archive, verify its checksum against a trusted copy of SHA256SUMS, and place `rex` on PATH. Then:

```sh
rex doctor
rex new my-app
cd my-app
rex dev
rex build
rex start
```

The native binary needs a compatible host OS/architecture/system loader. A source archive can build the CLI with `cargo install --path crates/rex-cli --locked`. Its build script only reads packaged assets, so installation no longer reaches outside the source package to find the examples or original framework.

These archives/checksums are unsigned and are generated locally. No crates.io package, GitHub release or other remote artifact has been uploaded. Registry publication requires the owner's package names/account and release policy; the delivered install path is the self-contained binary/source archive, not a claim that a registry package is already public.

## Maintaining the embedded SDK

After changing framework sources, Cargo manifests/lockfile or the starter, run `python3 scripts/package-sdk.py`. It refreshes `crates/rex-cli/assets/sdk.json` and `template.json` deterministically. `--check` rejects stale snapshots. Those assets are committed source files needed to compile the distributed CLI. The embedded SDK excludes the CLI itself to avoid recursive payloads. CI checks freshness, builds release archives and runs `python3 tests/cli/distribution.py RELEASE_DIR`.

Distribution acceptance verifies checksums, extracts the CLI away from its build tree, generates an app with empty PATH, checks relative SDK dependencies, compiles native/WASM from the generated app, extracts the source distribution and compiles its CLI. Full CLI acceptance separately exercises dev rebuild, optimized native/WASM builds, production integrity checks, relocation and standalone runtime operation. Archive acceptance uses Python 3.12+ for safe tar extraction; end users do not need Python to use the CLI binary.
