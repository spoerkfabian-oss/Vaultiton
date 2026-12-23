# Workflows

- `ci.yml`: format, linter and all tests on Linux and Windows, for every pull request. On `main`, `release.yml` runs it first.
- `release.yml`: builds all packages, installs them once, and on `main` publishes them as release `build-<n>`. The five newest stay. Changes to texts alone publish nothing.
