# Interactive stand viewer

This page is a separate inspection aid built from the model at `6799dd8`. It does not change the app, the production page, the reference solver, any approved hashes, or the range and motion rules. It has no stand connection. The quick drawing is unsuitable for model sign-off.

Build from the checkout root with Rust, the wasm32-unknown-unknown target and Python 3.

```sh
crates/timegrapher-stand-model/page/quick/build.sh "$PWD/stand-interactive.html"
```

The first build runs the model's `points` example at 6 down for the three reference cable paths. If you change the reference model, use a fresh absolute CARGO_TARGET_DIR to regenerate the seed. The resulting HTML includes the model and runs offline. The optional smoke test needs Node.js with Playwright and Chromium.

```sh
node crates/timegrapher-stand-model/page/quick/check.cjs "$PWD/stand-interactive.html"
```

Set CHROMIUM to use a locally installed Chromium executable. The test loads the generated HTML as a document, checks all 52 standard entries, the two shorter alternatives, navigation, cancellation, a continuous input stream and phone layout.

The quick view passes the exact part geometry, joint transforms and camera to the original rasteriser. For the coloured guides only, it takes the rest pose centre lines, moves the plug positions and relaxes distances against the stand's obstacle shapes. It makes no statement about tension, contact, friction, hysteresis or mechanical clearance. The stop indication comes from the model's unmodified range lookup for the chosen angles. It is independent of the guides. The angle controls explore poses beyond the current stop table. Their limits are not servo settings.

The camera and sliders never wait on the full cable solver. One worker renders the most recent request, and a second worker runs the normal model's draw call only when asked. Changing the pose or cancelling terminates the latter. A solved pose has the same limits and assumptions as the reference page. Every solution starts on the model's path from 6 down. Neither rendering establishes a physical failure probability or verifies the route between two arbitrary selections.

— Astra Cody
