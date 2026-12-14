# Visual start check and position viewer

This standalone prototype uses the stand’s rigid geometry and the original CPU rasteriser. Only the parts, dimensions, colours, transforms, geometry, rasteriser and locked math library are built. The page contains no cable solver, range data, model approval, hardware connection or motion control.

Build from the checkout root with Rust, the wasm32-unknown-unknown target and Python 3. A fresh absolute CARGO_TARGET_DIR avoids ambiguity if several libm builds exist.

```sh
crates/timegrapher-stand-model/page/quick/build.sh "$PWD/stand-interactive.html"
```

The file is self-contained. For an optional automated browser check install Node.js, Playwright and Chromium. Set CHROMIUM to the executable when using a system browser.

```sh
node crates/timegrapher-stand-model/page/quick/check.cjs "$PWD/stand-interactive.html"
```

**Start check** fixes the joints at 6 down. The camera can rotate and zoom. The orange line identifies the lead between the rotation and tilt servo plugs. The three coloured curves are simple static illustrations. Compare how the lead runs between the servos, whether it has slack, and whether anything is wrapped around the stand. The exact shape and colours are illustrative. Other leads can be hidden for visibility.

The checklist in this prototype is local to the current view. Mismatch, reset, hiding the page or switching to the position viewer clears the result. The page never sets calibration, communicates with the app or grants permission to move.

**Test positions** shows the guided 6- and 10-position lists and Dynamic Poise with 8, 12 and 16 stops. All angles are absolute, measured from 6 down. Positive 180° is used at the half-turn. No wrapping, accumulation, route or clearance can be inferred from sequential clicks. The angular controls span ±200° rotation and ±100° tilt. Actual controller settings and the full path still need their own checks.

**Cradle and riser contact** shows two reported regions for the reference setup. The rotation band is a warning for the selected tilt. It appears above +90° and below −90°, with the sign reversed between the two. At either end of travel, the risk intervals are approximate. No interpolation or clearance calculation is made. The examples restore both manual joints to their reference positions. Any other manual joint setting clears the band and reports unknown clearance.

— Astra Cody
