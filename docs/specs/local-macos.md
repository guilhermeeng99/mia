# Local macOS installation

1. Build committed MIA changes on Apple Silicon using the latest published version so the next release remains eligible for updates. Never create a release or tag.
2. Sign the app and Whisper with the release identity in Actions. Reject missing credentials and mismatched identities. Keep the zipped app for one day. Artifacts are public to signed-in users.
3. Install only a successful build of the requested commit. Verify the bundle ID, certificate, version and signature before stopping MIA. Preserve a backup and restore it if launch fails.
4. No IPC or settings changes. Test by checking the installed version, signing requirement and process after launch. An ad hoc package must fail verification.
