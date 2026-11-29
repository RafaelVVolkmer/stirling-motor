# Repository architecture

The Cargo workspace builds a browser application and five libraries. Every displayed physical value starts with a reading of the selected experiment. The playback controller passes that reading to the renderer and the inspector. Its clock converts wall time into physical time before advancing the integrator.

| Package | Direct internal dependencies | Responsibility |
|---|---|---|
| `stirling-engine` | Standard library only | SI parameters, continuous state, exact linkage, candle and draft, gas and regenerator, solid and water temperatures, shaft and displacer accelerations, midpoint integration and fuel exhaustion events. |
| `stirling-experiment` | engine | Commands, sampled readings, shared 64-reading history blocks, checkpoints, trial replay, calibration metadata, observable definitions and CSV export. The native compatibility module exposes the historical prescribed-angle calculation for comparison with the V18 fixture. |
| `stirling-lesson` | experiment | Equation catalog, stage manifest, physical crossings, pause, replay and branching. A render request carries the reading and its history. |
| `stirling-scene` | engine, experiment | Projection from a reading into camera coordinates, interaction tracks, vector surfaces, steel fibres, optional Ranim adapter and SVG export. |
| `stirling-inspector` | engine, experiment, lesson | Component formulas, live series, marker positions, cycle phase legend and SVG layout. |
| `stirling-app` | all five libraries | Browser lifecycle, Canvas2D caches, input and focus, inspector layout, incremental DOM updates and downloads. The library retains the `stirling_ranim` name used by the generated bindings. |

```text
Cargo.toml                      virtual workspace, package policy and release profile
.cargo/config.toml              strict host and WASM checks
apps/stirling/
  src/                          browser composition and adapters
  web/index.html                main HTML entry point
  web/pages/                    secondary HTML entry points
  web/style/                    player appearance and benchmark styles
  web/fragments/                accessible player shell with XML message bindings
  web/formatting/               responsive layout, inspector positioning and scrolling
  web/assets/icons/             original favicon
  web/vendor/carbon/            license for the Carbon icons
  examples/                     experiment CSV, render review and benchmark
  tests/                        integration tests for playback and the recording Canvas
crates/
  engine/src/                   parameters, state, kinematics, combustion, gas,
                                thermal_network, mechanism, dynamics and integrator
  experiment/src/               experiment, quantities and native reference fixtures adapter
  lesson/{src,content,locales}/ catalog, playback, equation expressions and XML UI translations
  scene/{src,assets}/           projection, geometry, compressed tracks and selection regions
  inspector/src/panels/         diagrams, formulas, graphs and the live cycle plot
tests/{fixtures,wasm}/          historical CSV and compiled recording test workspace
tests/verification/             contract matrix, numerical references, Z3 properties and fuzz inputs
scripts/                        Lua task entry point and build, audit and test modules
scripts/lib/                    subprocess, JSON, geometry and WebDriver libraries
tools/{stylua,selene}/          pinned formatter and analyzer configurations
temp/tools/bin/                 installed development executables
docs/references/                original equation PDFs
temp/                           generated builds, test results and package staging
release/bin/                    native executables for the build host
release/specs/                  exact lesson manifest and equation catalog
release/dist/                   public HTML, licenses and assets/{css,icons,js,wasm}
```

The engine evaluates each control volume, heat transfer and force at the same time level. It computes the observables once for each requested reading and reuses them for its rates. Cloning an experiment checkpoint also preserves the substep remainder, sample cadence and controller settings. Pixel coordinates belong to the scene crate.

`lua scripts/stirling.lua check` reads Cargo metadata and checks the dependency directions above. It also checks formatting, runs Clippy on host and WASM with warnings as errors, builds the feature-minimal configuration, generates Rustdoc, and lints the separate WASM recording workspace. Release builds use a single optimized code generation unit, whole-program LTO and integer overflow checks. The stable fuzz adapter uses separate coverage-instrumented compilation of the production engine. It disables LTO for compatibility with LLVM’s sanitizer instrumentation.

`lua scripts/stirling.lua lint-lua` checks Lua syntax, formatting and static diagnostics. The pinned StyLua configuration uses Lua 5.4, an 80-column target and three-space indentation. Selene uses the Lua 5.4 grammar and the standard-library declarations in `lua54.yml`. CI invokes the same commands as local development. [Lua standards](https://github.com/RafaelVVolkmer/libmemalloc/tree/main/docs/standards/lua) · [Rust standards](https://github.com/RafaelVVolkmer/libmemalloc/tree/main/docs/standards/rust)

## Physics acceptance criteria

| Concern | Independent observation or test oracle |
|---|---|
| Geometry and units | Compare fixed rod lengths and finite-difference volume Jacobians through the full revolution. Check membrane acceleration against both terms in the chain rule. Distinguish angular speed in rad/s from playback speed. |
| Combustion and thermal network | Check fuel and oxygen limits, extinction, diminishing wax and exact burnout within a substep. Sum the thermal energy ledger and include radiation, exhaust and external heat exchange. Assert temperature positivity and finite rates within the parameter envelope. |
| Gas and regenerator | Verify mole conservation and common pressure. Reverse the mass flow, check upstream enthalpy and identify which regenerator face exchanges heat. Test zero-flow and equal-temperature limits. |
| Forces and work | Compare integrated gauge-pressure torque power with mechanical work on the shaft. Compare absolute pressure work with the gas energy ledger. Their difference over an interval is atmospheric pressure times net volume change. Track kinetic and elastic storage, dissipative losses and brake output separately. Allow an open pressure–volume path during warm-up. |
| Solver convergence | Start from an identical full checkpoint and apply identical timed commands at steps of 1/2400, 1/4800 and 1/9600 s. Compare mean RPM, work over complete angular crossings, final temperatures and speed. Include slack/tension, contact and burnout event times. Current regression tolerances include 2% for mean RPM, 1% for mean cycle work and 0.1 K for selected temperatures. Use an absolute floor near zero. |
| Sustained motion and stopping | With the prepared initial state and one impulse, observe every one-second window for 240 s. Extinguish the candle, apply full brake for 60 s and inspect final displacement, speed and energy. Record initial conditions, seed, units and backend for every failure. |
| State mutation | Repeat a command at rest, flip the brake and flame in the same interval, pause at every guided stop and restore after history rollover. Fork a checkpoint, give one branch an impulse, and show that the parent remains unchanged. Restoring and replaying identical commands must reproduce readings, history and future sample times on the same build. |

For a calibrated prediction, record dimensions, membrane force versus displacement, coast-down, wax consumption, wall and water temperatures and shaft speed with uncertainties. Fit on one run and evaluate on a held-out run. Preserve the fitted parameter set and the original observations as separate versioned inputs.

## Verification scope and planned extensions

| Layer | Coverage and release evidence |
|---|---|
| Engine formal verification | Named Z3 obligations on exact reals. Each local premise set must give `sat` and its counterexample `unsat`. A contradictory control is run for every obligation. The corresponding Rust tests and tolerance budgets are listed in the [contract inventory](../tests/verification/contracts/internal.tsv). Bounded proofs of Rust control transitions remain future work. |
| Engine property tests and fuzzing | Seed cold, preheated, nearly exhausted, loaded, coasting and slack states. Generate physical commands and bounded advances. Assert finite observables, admissible controls, gas accounting, passive braking and reproducible continuation. Persist reduced failures as fast regression tests. Give long thermal histories dedicated deterministic scenarios. |
| Mutation testing | The contract gate injects one numerical mutant per catalog entry and named Rust mutations for force, enthalpy, contact, water, integration and metrology. Before Pages publication and on scheduled or manual runs, cargo-mutants tests the engine, cycle meter and quantities against the workspace suite in eight shards. Detection, survival, compilation failure and timeout have distinct outcomes. [Package and test selection](https://mutants.rs/workspaces.html) |
| Experiment and lesson | Exercise command and sampling order, truncated histories, clone independence, CSV units and precision, all 12 crossings, reverse motion and stall timeouts. Validate every quantity reference and all component formulas. Reject invalid catalog entries and replay malformed scenario inputs through public APIs. |
| Scene and inspector | Compare projected Bézier points and painter-order pixels at several angles and in both views. Compare hit regions to physical outlines in slack and taut poses. Test empty series, a one-point history, reverse rotation, tangent poles, graph cursor alignment, open cycles and label units. Bound cache memory and exercise repeated changes of selection. |
| Browser and WASM | A recording Canvas measures draw operations, path allocation and cache reuse. A deterministic WASM harness executes the same Rust adapter. Real browser tests consume `release/dist/`, cover keyboard and focus, scrolling, cutaway, CSV and the performance page. Give browser rasterization and CPU/RAF reports distinct evidence names. |
| End-to-end consistency | At a paused sample, compare scene time, formula value and units, both markers, displayed temperatures and the last CSV row. Repeat after changing speed, applying the brake and restoring a checkpoint. Use the same operation schedule on native and WASM. Use explicit floating-point tolerances across backends. |
| Automation and packaging | Fail on a missing prerequisite, unexpected SMT answer, empty test filter, modified test log, mismatched evidence hash or stale source fingerprint. Extract the source archive into a clean directory, check the favicon and generated bindings, and rebuild. |

Put deterministic tests, physical calculations, mocks and both browser engines on pull requests. Run bounded fuzz smoke tests on each revision. Run extended fuzz and generic mutation campaigns before publication and on schedule. Long-run drift studies and bounded implementation proofs are planned extensions. Publish a measurement only with its scope, toolchain, flags, input and result. Use the source fingerprint and evidence hashes to bind the reports to the archive. [Rust Fuzz Book](https://rust-fuzz.github.io/book/) · [cargo-mutants](https://mutants.rs/) · [Kani](https://model-checking.github.io/kani/)

## Further verification

The 15 exact-real Z3 checks, their local negative controls and the native refinement scenarios run in CI. Bounded proofs of Rust control flow with Kani, reviewed mutation outcomes beyond the engine, and experimental calibration on held-out prototype measurements are further work. At a shaft reversal the midpoint solver locates zero angular velocity, then applies static friction or releases the shaft for the rest of the step.
