# Local macOS installation

1. Build committed MIA changes on Apple Silicon using the latest published version so the next release remains eligible for updates. Never create a release or tag.
2. Sign the app and Whisper with the release identity in Actions. Reject missing credentials and mismatched identities. Keep the zipped app for one day. Artifacts are public to signed-in users.
3. Install only a successful build of the requested commit. Verify the bundle ID, certificate, version and signature before stopping MIA. Preserve a backup and restore it if launch fails.
4. No IPC or settings changes. Test by checking the installed version, signing requirement and process after launch. An ad hoc package must fail verification.

## Usage

Push committed app changes to `thize/chore-sync-local-changes`, then run
`./scripts/install-local-macos.sh` from this checkout with Bash, authenticated GitHub CLI and jq.
The installer waits for the matching Actions run, checks the current public release version
and restarts MIA. Finish any dictation before running it. The previous bundle stays under
`~/Library/Application Support/MIA-backup-<version>.*`.

Only app and workflow changes trigger a build on that branch. After the workflow reaches
the default branch, use `gh workflow run local-macos.yml --ref <branch>` for other branches.
If the artifact expires or the published version changes, rerun the build in Actions.
Certificate rotation requires updating the pinned requirement in both files after checking
the new release's designated requirement with `codesign -dr -`.
