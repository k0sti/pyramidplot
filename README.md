# pyramidplot

Log-time visualizer for live FIPS node stats. Implementation plans live in the Obsidian vault: `~/Obsidian/vault/Projects/PyramidPlot/superpowers/plans/`.

## Quick start

    # Build WASM
    cd pyramid-core && wasm-pack build --target web --out-dir ../frontend/src/wasm
    # Run bridge (talks to FIPS Unix socket, serves :8088)
    cd fips-bridge && cargo run --release
    # Run frontend (vite dev server on :5173)
    cd frontend && bun install && bun run dev
