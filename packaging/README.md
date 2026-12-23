# Packaging

`linux/`: the start-menu entry and the description for software centres. `scripts/make-linux-packages.sh` puts both into the `.deb` and `.rpm`.

The Windows setup is described in `crates/vault-app/Cargo.toml` (`package.metadata.packager`).
