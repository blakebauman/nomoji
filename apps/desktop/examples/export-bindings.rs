//! Writes `packages/ipc/src/bindings.ts`. Run with `pnpm gen:ipc`.

use std::path::Path;

use specta_typescript::Typescript;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let out = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packages/ipc/src/bindings.ts");
    nomoji_desktop::ipc().export(Typescript::default(), out)?;
    Ok(())
}
