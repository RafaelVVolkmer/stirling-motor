# Motor de Stirling

An interactive Rust and WebAssembly model of a tin-can Stirling engine. The scene, equations, temperature readings and charts use the same physical experiment. The upper-left language selector switches between Portuguese, English and Spanish and remembers the choice in the browser. This repository’s development instructions and maintained automation are in English. [Repository architecture and verification plan](docs/architecture.md)

## Build and run

Install Lua 5.4 with the libuv binding (`lua-luv` on Ubuntu), the Rust toolchain specified in `rust-toolchain.toml`, the WASM target and the matching wasm-bindgen CLI. Run commands from the repository root.

```text
rustup toolchain install 1.100.0 --profile minimal --component rustfmt,clippy --target wasm32-unknown-unknown
cargo install wasm-bindgen-cli --version 0.2.130 --locked
lua scripts/stirling.lua serve
```

Open `http://127.0.0.1:8081/`. An optional port follows `serve`. Run `build` to produce the native tools in `release/bin/`, the lesson specifications in `release/specs/`, and the deployable site in `release/dist/`. `serve-existing` serves that site. Both HTML pages resolve assets relative to the deployment prefix. The page title is **Motor de Stirling** and the favicon is `assets/icons/stirling-favicon.ico`.

The browser starts downloading the JavaScript module and WebAssembly in parallel. Cargo packs the original vector tracks and hit regions by storing coordinate differences between angular samples. Values that cannot round-trip through the compact representation retain their full floating-point bits. Cargo also runs the nominal 100-second warm-up once at build time and embeds its checkpoint. Custom calibrations still use the solver for their own warm-up.

In the cutaway, translucent red and blue identify the hot and cold gas spaces. Suspended air particles move in both gas spaces. Individual violet tracers pass between the peripheral fibres of the moving regenerator. Their pale tips show the direction of transfer. Their displacement follows the fraction of the sealed charge in the hot cell, including when the flow reverses or a checkpoint is restored. The gas pressure equation uses the absolute temperatures of both regions in kelvin. A tan rubber band clamps the folded balloon diaphragm around the green can while its centre follows the linkage.

The build renders the initial chart and temperatures from the first recorded state. When changing the engine artwork, regenerate its opening image from that same state using GdkPixbuf with SVG support and ImageMagick.

```sh
release/bin/render_review --opening temp/opening.svg > /dev/null
gdk-pixbuf-thumbnailer -s 1600 temp/opening.svg temp/opening.png
convert temp/opening.png -crop 900x700+0+0 +repage -quality 88 apps/stirling/web/assets/images/opening-engine.webp
```

## Local preview and GitHub Pages

Run `lua scripts/stirling.lua serve 8081` to build and serve the site at `http://127.0.0.1:8081/`. After creating the GitHub repository, choose **Settings → Pages → Build and deployment → Source → GitHub Actions**. Pull requests and pushes to `main` run the reusable validation workflow. It checks the native suite and physical contracts, both fuzz targets with Rust nightly and Clang, native and WASM quality checks, coverage, dependencies, rendering, Chrome and Firefox, accessibility and the clean source-package rebuild. On `main`, Pages publishes the site built and exercised in that run after the required jobs pass. The deployment job reports the public URL. For a local Chromium smoke test, run `lua scripts/stirling.lua browser-smoke` after a build. [GitHub Pages configuration](https://docs.github.com/en/pages/getting-started-with-github-pages/using-custom-workflows-with-github-pages)

## Interface text and agent access

Edit the versioned [XML catalog](crates/lesson/locales/ui.xml) to change interface copy, chart descriptions, stage explanations or accessible names. Each ID has Portuguese, English and Spanish text. Numbered arguments such as `{0}` may change position across languages. Cargo checks the catalog during compilation. The equation expressions and unit symbols are shared across languages. Rebuild to publish edits. The initial HTML shows the paused lesson in Portuguese, with the engine drawing, chart and instrument readings visible while WebAssembly starts. The live renderer reuses the same controls and canvas. The opening HTML embeds its layout styles so a cached page stays styled across deployments. The JavaScript module and its matching WASM binary have content-based URLs. If an older module is unavailable, the page loads the current pair through the stable module entry point. A startup error keeps the lesson visible, shows the technical detail on request and offers a retry that fetches the current page.

The player exposes landmarks, named keyboard controls, component buttons, selected tabs, live status messages and chart summaries to the browser accessibility tree. The browser suite checks computed roles and names in both engines and saves Chromium’s accessibility tree in `temp/reports/browser/`. In browsers with WebMCP enabled, a connected agent can call `read_experiment`, `list_equations` and `select_equation`. Each equation in `list_equations` includes its index, localized title, expression and localized `effect` explaining how it applies. The selection tool takes a component ID and a zero-based equation index from the list. Both selection and reading return the active equation group in `component` and its index in `equation`. The separate `highlighted_component` field follows the assembly when the angles tab is open. Selecting an equation preserves physical time. [WebMCP specification](https://webmachinelearning.github.io/webmcp/)

For local Chrome testing, enable `chrome://flags/#enable-webmcp-testing`, relaunch Chrome and open the simulator at `http://127.0.0.1:8081/`. In **DevTools → Application → WebMCP → Available Tools**, run `read_experiment` with `{}` to see a physical reading in the invocation history. [Chrome local setup](https://developer.chrome.com/docs/ai/webmcp#local_webmcp) · [DevTools panel](https://developer.chrome.com/docs/devtools/application/webmcp)

If the list is empty, inspect `document.documentElement.dataset.webmcpStatus` in the Console. The current player reports `loading` during startup, `unavailable` when the browser exposes no registration API, and `ready` after the browser accepts all three tools. For `partial` or `failed`, the Console identifies the rejected tool and the browser's reason. A module download, WASM fetch or initialization failure sets `startup-failed` and displays a retry button. An absent attribute on the player home page indicates an older build.

## Explore the experiment

The opening recording uses a 100-second preheat, atmospheric charge equalization and one initial impulse. Select a component or its label to see its equations. The inspector offers 14 components with 74 equation entries and nine crank-angle relations. Select an equation to see its chart and the pressure–volume trace of that run. The chevron expands the equation in place to explain its symbols. Back returns to the component’s equation list and then to the engine overview. Hover over the time plot or focus it and use the arrow keys to inspect measured samples. The four numbered controls below the plots explain the phases of the ideal cycle. The symbol legend opens from the information button. The temperature strip shows the base, combustion gases and water in degrees Celsius, with kelvin below.

The cutaway checkbox sits in the lower right of the engine view. Select the stage count above Play to open the stage picker. Its bounds and the equation cards stay fixed as the text changes. The pencil lets you annotate the engine and charts with freehand strokes, circles, squares, lines and arrows. Choose a swatch to change colour, undo the last mark, or clear the drawing. Press Escape or the pencil again to resume interaction with the marked-up screen.

Each equation in the stage menu’s physics guide opens its component graph through **View graph**. The diaphragm graphs the absolute gas force on its inner face. Working air includes the ideal gas law, the change in gas internal energy, boundary work and thermal efficiency per turn, and the ideal Carnot limit. The chamber also shows the gas law and cycle work. The hot and cold walls share the Carnot graph, and the hot base also shows thermal efficiency. For a recorded full turn, choose stage 12/12 before selecting the equation. The cycle work and efficiency plots use completed turns, including thermal storage changes during warm-up.

The 12 guided observations are saved physical states. A stored observation can be restored and continued. Run settings let you extinguish or light the candle, remove or add water, give the CD an impulse, and reset to the selected starting condition. Brake, ventilation and playback speed are also adjustable. Draining removes the water and its stored heat. The empty steel jacket exchanges heat across air with an estimated film coefficient of 8 W/(m²·K). A refill mixes the nominal mass of ambient-temperature water with the jacket. Both actions are recorded in the trial. A live step waits up to three physical seconds for its crossing. The `0.05×` setting changes playback time while velocities and powers remain in physical units. Pausing freezes the state. With time running and the shaft at rest, combustion and heat transfer can continue. A hidden document suspends the playback clock. A callback gap contributes at most 250 ms of playback time.

The chart legend identifies isothermal expansion, isochoric cooling, isothermal compression and isochoric heating as ideal teaching sectors. The measured variables on the trace come from the dynamic model, including during transient or incomplete revolutions. CSV export includes the current window of up to 3,601 readings (about 30 seconds at the nominal sampling cadence). On long time traces each of 200 time bands retains its first, last, minimum and maximum values in chronological order. Operator commands and angular discontinuities split bands. Boundary work, gauge-pressure work, brake power and cumulative brake energy have distinct meanings. Stored heat and the initial impulse can contribute to brake output during transients.

The exterior and teaching cut share the same pose. The covered crank, inverted-U opening, vent holes, metal water jacket and blue water are defined by the scene geometry. The equation reader keeps its temperature strip and header fixed. Long lists and the angle view scroll between them. The torque illustration has a separate dialog on small screens.

## Physical model and provenance

| Subsystem | Dynamics and assumptions |
|---|---|
| Candle and wick | Wax inventory, fuel feed, wick temperature, oxygen availability, heat release and extinction. Burning is split at fuel exhaustion within an integration step. |
| Stand, chamber and jacket | Buoyancy-driven draft, exhaust, finite wall and water heat capacities, axial conduction, convection and radiation. The lower stand and water jacket assume 0.22 mm steel. The green chamber is aluminum. |
| Working gas and regenerator | Two ideal-gas control volumes share a pressure and exchange moles and enthalpy. Two thermal masses represent the steel wool. The energy balance uses absolute boundary work. |
| Membrane and linkage | Fixed rod lengths, nonlinear diaphragm elasticity and equivalent moving inertia. Gas torque uses gauge pressure times the volume Jacobian. |
| Displacer and nylon | Independent displacer position and speed, unilateral tension, slack, damping, gravity and end contact. |
| Flywheel and brake | Annular disk inertia, bearing drag, an explicit impulse and viscous load. A fixed-step midpoint integrator advances at 1/2400 s. |

The candle reference uses an open-air burn rate of 0.105 g/min, a lower heating value of 43.3 MJ/kg and a mean flame height of 42 mm. The enclosed stand uses estimated heat-transfer and ventilation coefficients. The gas equations use the first law for control volumes with enthalpy transport. [NIST candle study](https://www.nist.gov/publications/characterization-candle-flames) · [Urieli’s Stirling analysis](https://people.ohio.edu/urieli/stirling/adiabatic/adiabatic.html)

| Geometric or operating input | Source and value |
|---|---|
| Drawing scale | Nominal 120 mm optical disc, projected height and camera tilt. [ECMA-130](https://ecma-international.org/wp-content/uploads/ECMA-130_2nd_edition_june_1996.pdf) |
| Stand and water jacket diameters | 101.19 mm and 89.51 mm from original silhouettes |
| Linkage | Lateral radius 7.99 mm, central radius 17.32 mm, rod length 63.93 mm |
| Steel wool envelope | Height 42.80 mm and nominal diameter 43.16 mm |
| Candle | Diameter 21 mm, initial wax height 21.79 mm, calculated mass 6.72 g |
| Water | Initial mass 90.47 g from the assumed annular volume |
| Membrane and losses | Effective radius 10.44 mm, film coefficient 100 W/(m²·K), dry friction torque 0.06 mN·m and viscous friction 0.004 mN·m·s/rad |

Geometry, membrane stiffness, pretension, inertia, friction and heat transfer require prototype measurements to predict actual RPM, temperatures or output power. The model assumes rigid housings, liquid water, uniform gas pressure and lumped temperatures. The original generator for the 121 imported vector samples was unavailable. New wool, material surfaces, shell corrections and projected hit contours are reproducible from the supplied assets. Run `lua scripts/stirling.lua assets` after importing compatible tracks. Asset preparation uses gzip, SHA-256 and ImageMagick.

## Calibrating and reproducing a trial

Use Upload to open a local trial or a physical model with its calibration metadata. Download offers the current CSV window, the complete versioned JSON trial, or the model and metadata alone. A saved trial resumes paused with its original observations, control settings, sampling phase and fractional solver step. Reset returns to the imported checkpoint. The file includes the build identifier, source commit when available, initial condition, timed commands, observation units and energy balance in joules. Exact continuation checks the solver build and target. The native comparison tool can also read a compatible browser trial and replay its inputs on the current solver.

Generate a starting calibration with the native tool below. Set a distinct dataset ID and use the unit, origin and absolute uncertainty for each value. A null uncertainty means that it has not been quantified. The configurable inputs cover linkage dimensions, moving mass, flywheel inertia, effective diaphragm geometry and elasticity, bearing losses, combustion, gas and regenerator heat transfer, hot-wall capacity, water temperature and initial fuel. Calibration files retain the drawing's chamber dimensions and authored assembly view.

```sh
cargo run --release --locked --example experiment -- --default-calibration > nominal.json
cargo run --release --locked --example experiment -- --export-trial --calibration nominal.json > cold-trial.json
cargo run --release --locked --example experiment -- --verify-trial cold-trial.json
cargo run --release --locked --example experiment -- --compare cold-trial.json observations.csv
cargo run --release --locked --example experiment -- --compare cold-trial.json observations.csv candidate.json
```

`--verify-trial` replays the journal from its initial checkpoint and checks every retained observation, the final controls and the sampling phase against the current solver. It exits with an error on the first discrepancy. The fractional time left before the next solver step is range-checked on import. Commands record accepted step times, so their timestamps alone cannot reconstruct that fraction.

The native comparison runs the same verification automatically for a matching build. When comparing across builds, use `--verify-trial` with the originating solver for an exact reference. Browser import checks checkpoint admissibility, one step of evolution, the local gas-cell thermal time scale relative to the solver step, and the progression of irreversible transfers and remaining fuel. Long trials open without replaying the whole journal.

A measurement CSV starts with `time_s,rpm,base_k,water_k,wax_kg`. Use a decimal point, ordered physical times inside the trial and empty fields for unmeasured quantities. The comparison replays every command, including commands older than the displayed history, samples the nearest solver step and reports sample count and RMSE in each column's unit. A candidate calibration repeats the saved cold or 100-second preheat preparation. A custom initial checkpoint uses its recorded parameters.

For prototype work, record the run ID, instruments, uncertainties and command times alongside the raw observations. A free spin-down constrains bearing losses, a force–displacement measurement constrains diaphragm stiffness and preload, and candle mass and wall/water temperatures constrain combustion and heat transfer. Fit on one run and evaluate the same parameters against a separate held-out run. No prototype measurements are bundled.

The `energy_j` report covers the interval from the trial origin to the exported checkpoint. It accounts for fuel, ignition and hand inputs, thermal and mechanical storage, atmospheric work, brake output, heat rejected and losses in the bearing, nylon, displacer and stops. Its signed residual is the supplied energy minus storage change and outputs.

## Verification and distribution

```text
lua scripts/stirling.lua tools
lua scripts/stirling.lua lint-lua
lua scripts/stirling.lua check
lua scripts/stirling.lua help
lua scripts/stirling.lua test
lua scripts/stirling.lua math
lua scripts/stirling.lua state
lua scripts/stirling.lua stress
lua scripts/stirling.lua formal
lua scripts/stirling.lua contracts
lua scripts/stirling.lua build
lua scripts/stirling.lua mock
lua scripts/stirling.lua browser
```

The first and repeat navigation timings from a new Chromium or Firefox profile are recorded in `temp/reports/browser/*-startup.json`. They end when the first frame is drawn and the controls accept input. The WASM Canvas report separately times geometry, hit regions, lesson preparation and drawing under Node.

The sustained-motion regression runs 240 physical seconds on a single impulse, followed by 60 seconds with the flame off and full brake. The refinement suite compares three step sizes through free running, braking, nylon re-engagement, contact and fuel exhaustion. Native Canvas tests compare projected curves and count draw operations. The test WASM runs those adapters under Node using generated bindings. The WebDriver suite loads the distributed application in Chromium and Firefox. The optional `benchmark.html` measures visible RAF intervals, callback CPU time and WASM linear memory at viewport widths of 1280 and 390 pixels. At each width it measures the overview and gas chart at 0.05×, then measures the gas chart at 2× after all 3,601 history slots fill. The JSON report includes playback speed, starting sample count and P95 times for the solver, Canvas scene, SVG generation and panel update. In validation, the same harness measures the candidate and the reference player from `b1d4372` on the same runner and browser. Initial regression budgets allow a 35% increase plus 2 ms for callback P95 and 4 MiB for WASM memory. Two batches of 40 component changes check for additional growth beyond the reference plus 2 MiB. The pause check allows zero callbacks in 500 ms. Both reports are retained. The native benchmark compares advancing a full history at 2× with and without a newly held checkpoint.

The `contracts` task checks every published relation against Rust observations, its physical domain, SI dimensions and a separate numerical oracle. It exercises deliberately incorrect equations and Rust implementations and writes the results and tolerances to `temp/reports/validation/contracts.json`. Pages requires this evidence from the revision being built. [Physical contract matrix and domains](tests/verification/contracts/README.md)

Additional tasks require their respective tools. `formal`, `contracts` and `audit` use Lua 5.4, lua-luv and Z3. The CI evidence checker runs its regression suite in Lua. `fuzz` uses cargo-fuzz and the pinned nightly. On Linux, `fuzz-local` runs the engine and calibration inputs with rustc and Clang’s libFuzzer runtime. `mutants` uses cargo-mutants. `coverage` uses cargo-llvm-cov and matching LLVM tools. `render` uses the librsvg GDK Pixbuf loader, its thumbnailer and ImageMagick. `browser` requires curl, Chrome/ChromeDriver and Firefox/geckodriver. `web-audit` uses the external axe and Lighthouse CLIs. The CI workflow records installation commands and pins the Rust tools it installs.

For an audited source distribution, run `audit`, run the desired evidence producers, then run `collect` and `package`. The result is `release/stirling-sources.zip`. Run `verify-package` to rebuild the site and its release tests from a fresh extraction. The audit fingerprints the active manifests, source, documentation, root LICENSE, favicon, licensed assets and tests. The site includes the project license at `licenses/LICENSE` alongside the Carbon icon and IBM Plex font licenses. Collection records hashes for reports produced since that audit. Packaging verifies the source fingerprint, test log and collected files before replacing the ZIP. Compiled test binaries and Cargo build caches are excluded.

Cargo outputs, browser downloads, intermediate files and validation reports are written under `temp/`. Run `lua scripts/stirling.lua clean` to clear them after packaging. The `tools` task installs StyLua and Selene in `temp/tools/bin/`. Their configurations are in `tools/stylua/` and `tools/selene/`.

The original equation sheets are available under `docs/references/`. [Oscillations](docs/references/formulario_oscilacoes.pdf) · [Reference formulas](docs/references/formulario_referencia.pdf)
