# Tide versions and PyPI releases

[TideMark](https://github.com/Qingbolan/TideMark) 1.0.0 resolves the version from Git. Use a complete checkout with its annotated release tags. The [policy](.tidemark.toml) uses local tags, UTC+08:00 and no cache. An annotated `v1.0.0` on the first stable commit establishes epoch 1. The same commit resolves to `1.0.0`. Subsequent coordinates follow Tide's epoch, day and commit index. Reserve annotated tags for new epochs. Use lightweight tags matching the resolved coordinate for ordinary releases. Never move a published tag.

## Local builds

```sh
cargo install --git https://github.com/Qingbolan/TideMark --rev d0fadb4db3f15e329e9cce2d99a6c629560d045c --locked --bin tide
python scripts/version.py show
python scripts/version.py sync
python scripts/version.py check
cargo test --locked --workspace --all-targets
maturin build --locked --release -o dist
maturin sdist -o dist
python -m twine check --strict dist/*
```

Use a fresh output directory for each version. Run sync before packaging from a Git checkout. The stored snapshot allows wheel and source distribution consumers to install without Git or Tide. Both Cargo crates inherit the workspace version. Maturin reads it from the binding crate. The sync command also updates the two local lockfile entries and default configuration metadata.

## Publishing

The [platform workflow](.github/workflows/platforms.yml) resolves Tide once, binds the result to the checked-out commit and passes the receipt to each build job. Each job verifies the commit, installs its wheel and runs tests outside the checkout. CI validates five wheels and one source archive. Only the separate publication job can request an OIDC token.

For the existing PyPI project `silantui`, register a [trusted publisher](https://docs.pypi.org/trusted-publishers/adding-a-publisher/) with owner `Qingbolan`, repository `silantui`, workflow `platforms.yml` and GitHub environment `pypi`. Protect that environment with the project's release approval rules.

The workflow must exist on the default branch and the release tag must be available on GitHub. Pushes and pull requests only build and test. After release approval, dispatch the workflow against the intended version tag. For the first stable release use the following command.

```sh
gh workflow run platforms.yml --ref v1.0.0 -f publish=true
```

Verify the [published files](https://pypi.org/project/silantui/#files) and install the pinned release in a fresh environment before updating downstream CI.
