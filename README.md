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

## Local preview and GitHub Pages

Run `lua scripts/stirling.lua serve 8081` to build and serve the site at `http://127.0.0.1:8081/`. After creating the GitHub repository, choose **Settings → Pages → Build and deployment → Source → GitHub Actions**. A successful push to the default branch publishes `release/dist/`; the deployment job reports the public URL. GitHub hosts the published copy independently of the local server. [GitHub Pages configuration](https://docs.github.com/en/pages/getting-started-with-github-pages/using-custom-workflows-with-github-pages)

## Interface text and agent access

Edit the versioned [XML catalog](crates/lesson/locales/ui.xml) to change interface copy, chart descriptions, stage explanations or accessible names. Each ID has Portuguese, English and Spanish text. Numbered arguments such as `{0}` may change position across languages. Cargo checks the catalog during compilation. The equation expressions and unit symbols are shared across languages. Rebuild to publish edits. The initial static HTML, including its loading and JavaScript-disabled messages, uses Portuguese.

The player exposes landmarks, named keyboard controls, component buttons, selected tabs, live status messages and chart summaries to the browser accessibility tree. The browser suite checks computed roles and names in both engines and saves Chromium’s accessibility tree in `temp/reports/browser/`. In browsers with WebMCP enabled, a connected agent can call `read_experiment`, `list_equations` and `select_equation`. Each equation in `list_equations` includes its index, localized title, expression and localized `effect` explaining how it applies. The selection tool takes a component ID and a zero-based equation index from the list. It changes the inspector without advancing physical time. [WebMCP specification](https://webmachinelearning.github.io/webmcp/)

For local Chrome testing, enable `chrome://flags/#enable-webmcp-testing`, relaunch Chrome and open the simulator at `http://127.0.0.1:8081/`. In **DevTools → Application → WebMCP → Available Tools**, run `read_experiment` with `{}` to see a physical reading in the invocation history. [Chrome local setup](https://developer.chrome.com/docs/ai/webmcp#local_webmcp) · [DevTools panel](https://developer.chrome.com/docs/devtools/application/webmcp)

If the list is empty, inspect `document.documentElement.dataset.webmcpStatus` in the Console. The current player reports `loading` during startup, `unavailable` when the browser exposes no registration API, and `ready` after the browser accepts all three tools. For `partial` or `failed`, the Console identifies the rejected tool and the browser's reason. A `startup-failed` value indicates an application initialization error. An absent attribute on the player home page indicates an older build.

## Explore the experiment

The opening recording uses a 100-second preheat, atmospheric charge equalization and one initial impulse. Select a component or its label to see its equations. The inspector offers 14 components, 63 formulas and nine crank-angle relations. Select an equation to see its chart and the pressure–volume trace of that run. The down arrow returns to its list. The back arrow returns to the engine overview. The symbol legend opens from the information button. The temperature strip shows the base, combustion gases and water in kelvin and degrees Celsius.

The 12 guided observations are saved physical states. A stored observation can be restored and continued. Starting cold or preheated at rest, applying an impulse, changing the brake and adjusting ventilation are explicit controls. A live step waits up to three physical seconds for its crossing. The `0.05×` setting changes playback time while velocities and powers remain in physical units. Pausing freezes the state. With time running and the shaft at rest, combustion and heat transfer can continue. A hidden document suspends the playback clock. A callback gap contributes at most 250 ms of playback time.

The chart legend identifies isothermal expansion, isochoric cooling, isothermal compression and isochoric heating as ideal teaching sectors. The measured variables on the trace come from the dynamic model, including during transient or incomplete revolutions. CSV export includes the visible history and its current reading. Boundary work, gauge-pressure work, brake power and cumulative brake energy have distinct meanings. Stored heat and the initial impulse can contribute to brake output during transients.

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
lua scripts/stirling.lua build
lua scripts/stirling.lua mock
lua scripts/stirling.lua browser
```

The sustained-motion regression runs 240 physical seconds on a single impulse, followed by 60 seconds with the flame off and full brake. The refinement suite compares three step sizes through free running, braking, nylon re-engagement, contact and fuel exhaustion. Native Canvas tests compare projected curves and count draw operations. The test WASM runs those adapters under Node using generated bindings. The WebDriver suite loads the distributed application in Chromium and Firefox. The optional `benchmark.html` measures visible RAF intervals, callback CPU time and WASM linear memory at viewport widths of 1280 and 390 pixels. At each width it measures the overview and gas chart at 0.05×, then measures the gas chart at 2× after all 3,601 history slots fill. The JSON report includes playback speed and the sample count at the start of each measurement.

Additional tasks require their respective tools. `formal` uses Z3. `fuzz` uses cargo-fuzz and the pinned nightly. On Linux, `fuzz-local` runs the same inputs with rustc and Clang’s libFuzzer runtime. `mutants` uses cargo-mutants. `coverage` uses cargo-llvm-cov and matching LLVM tools. `render` uses the librsvg GDK Pixbuf loader, its thumbnailer and ImageMagick. `browser` requires curl, Chrome/ChromeDriver and Firefox/geckodriver. `web-audit` uses the external axe and Lighthouse CLIs. The CI workflow records installation commands and pins the Rust tools it installs.

For an audited source distribution, run `audit`, run the desired evidence producers, then run `collect` and `package`. The result is `release/stirling-sources.zip`. Run `verify-package` to rebuild the site and its release tests from a fresh extraction. The audit fingerprints the active manifests, source, documentation, favicon, licensed assets and tests. Collection records hashes for reports produced since that audit. Packaging verifies the source fingerprint, test log and collected files before replacing the ZIP. Compiled test binaries and Cargo build caches are excluded.

Cargo outputs, browser downloads, intermediate files and validation reports are written under `temp/`. Run `lua scripts/stirling.lua clean` to clear them after packaging. The `tools` task installs StyLua and Selene in `temp/tools/bin/`. Their configurations are in `tools/stylua/` and `tools/selene/`.

The original equation sheets are available under `docs/references/`. [Oscillations](docs/references/formulario_oscilacoes.pdf) · [Reference formulas](docs/references/formulario_referencia.pdf)
