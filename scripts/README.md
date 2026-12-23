# Scripts

- `check.sh`: all checks that must pass before a commit. The last line is `ALLGREEN` or `RED`. On Windows run it in Git Bash.

## Remote control

`crates/vault-app/examples/remote.rs` runs the real window without a screen. The first argument is a folder for its index, then come the steps:

```bash
cargo run -p vault-app --example remote -- /tmp/vaultiton add-folder ~/Music wait click Musiton wait screenshot screenshots/musiton.png
```

Steps: `add-folder PATH`, `click LABEL`, `hover LABEL`, `type TEXT` (into the search field), `wait` (until all work is done), `list` (everything on screen), `screenshot FILE.png`. It needs a Vulkan driver; the software driver `lavapipe` is enough.
