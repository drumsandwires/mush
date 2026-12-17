# Self-hosted macOS runner (mac mini)

Purpose: run the `build + test (macos-latest)` CI job on the mac mini because
hosted macOS runners are heavily contended.

Status: NOT YET SET UP.

## Prerequisites

- Admin access to the mac mini and to the GitHub repo (Settings → Actions).
- Know the architecture: `uname -m` (`arm64` or `x86_64`). Check the runner
  releases page supports your macOS version, especially on an Intel mini.
- Decide whether the repo is public or private. See "Security" below.

## 1. Create a dedicated user

Do not run the runner as your own account.

    sudo sysadminctl -addUser ghrunner -fullName "GitHub Runner" -password -

For a headless server, enable auto-login for this user (System Settings →
Users & Groups), because the runner service is a LaunchAgent and only runs
while the user is logged in.

## 2. Install build prerequisites (as ghrunner)

- Homebrew
- `brew install zeromq pkg-config`
- rustup (stable toolchain, with `rustfmt` and `clippy` components)
- Make sure Homebrew is on the runner's PATH: add its bin directory
  (`/opt/homebrew/bin` on ARM, `/usr/local/bin` on Intel) to the runner's
  `.path` file in the runner directory, or set it in the workflow.

## 3. Register the runner

1. Repo → Settings → Actions → Runners → New self-hosted runner → macOS.
2. As `ghrunner`, run the download and `./config.sh` commands GitHub shows.
   Use the label `mac-mini` (for example `--labels mac-mini`).
3. Install and start it as a service:

        ./svc.sh install
        ./svc.sh start

4. Reboot once and confirm the runner shows as "Idle" in GitHub.

## 4. Update the workflow

In `.github/workflows/ci.yml`, change the `build` job matrix:

    strategy:
      fail-fast: false
      matrix:
        include:
          - os: ubuntu-latest
            runner: ubuntu-latest
          - os: macos-latest
            runner: [self-hosted, macOS, mac-mini]
    runs-on: ${{ matrix.runner }}

Notes:
- Keep `matrix.os` as the display name so the required check name stays
  `build + test (macos-latest)`.
- `runner.os` is still `macOS`, so the existing conditions work.
- The `brew install` step can be skipped on the mini, since the packages are
  installed once by hand (`if: runner.os == 'macOS' && !contains(runner.labels, 'self-hosted')`).
- `Swatinem/rust-cache` is unnecessary on a persistent machine. Skip it there.

## 5. Cleanup step (recommended)

Add a final step to the job to kill leftovers from hung tests:

    - name: Cleanup
      if: always() && runner.os == 'macOS'
      run: pkill -f mish || true

## Security

- Never use a self-hosted runner on a public repo that accepts fork PRs:
  a PR can run arbitrary code on your network.
- If the repo is public, set Settings → Actions → General → "Require approval
  for all outside collaborators", or restrict the runner to a runner group
  limited to trusted repos.
- Run the runner as the unprivileged `ghrunner` user, with no access to your
  personal files or credentials.

## Operational notes

- State persists between runs (`target/`, cargo registry). Builds are fast, but
  stale state can cause odd failures. Clear it with `cargo clean` if needed.
- One job runs at a time, so PRs queue. The workflow's `concurrency` group
  cancels superseded PR runs.
- If the mini is off, the macOS job waits until it times out. Do not make the
  macOS check required until the runner has been reliable for a while.
- Keep macOS and Homebrew updated, and update the runner software (it
  self-updates, but check the service is still running after upgrades).

## Later

- Enable the IAC Driver in Audio MIDI Setup to allow the `midi_hw_` tests in an
  opt-in job after the `MidiBackend` work.

## Sources

- https://docs.github.com/en/actions/hosting-your-own-runners/managing-self-hosted-runners/about-self-hosted-runners
- https://docs.github.com/en/actions/hosting-your-own-runners/managing-self-hosted-runners/adding-self-hosted-runners
- https://docs.github.com/en/actions/security-for-github-actions/security-guides/security-hardening-for-github-actions#hardening-for-self-hosted-runners
