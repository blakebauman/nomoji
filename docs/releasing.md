# Releasing

## Make a release

1. Set `version` in `Cargo.toml`, run `cargo check` to update `Cargo.lock`, and push to `main`.
2. When CI has passed, push a tag for that commit:

   ```sh
   git tag v0.1.0
   git push origin v0.1.0
   ```

3. The Release workflow builds the installer and drafts a release on GitHub. Try the installer, edit the notes, and publish it.

To build the installer without a release, run the Release workflow by hand. It is kept with the run.

The installer is a `.dmg` for macOS 14 or later, on Apple silicon and Intel.

`SHA256SUMS` has its hash. The app doesn't update itself, since it connects to nothing but the models that the user sets up.

## Signing

Until these repository secrets are set, builds aren't signed by a known developer, and macOS refuses to open them until the user allows it in **System Settings > Privacy & Security**. They need a paid Apple Developer account.

| Secret                       | What it is                                                                      |
| ---------------------------- | ------------------------------------------------------------------------------- |
| `APPLE_CERTIFICATE`          | A Developer ID Application certificate and its key, as a `.p12` file in base64  |
| `APPLE_CERTIFICATE_PASSWORD` | That file's password                                                            |
| `APPLE_API_ISSUER`           | The issuer ID of an App Store Connect API key, with which Apple notarizes it    |
| `APPLE_API_KEY`              | That key's ID                                                                   |
| `APPLE_API_KEY_FILE`         | The contents of its `.p8` file                                                  |

Anyone who can push a workflow to this repository can use them.
