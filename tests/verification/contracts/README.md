# Physical equation contracts

Run `lua scripts/stirling.lua contracts` from the repository root with the pinned Rust toolchain, Lua 5.4, lua-luv and Z3. The result is `temp/reports/validation/contracts.json`. Run `lua scripts/stirling.lua formal` for the exact-real obligations and their negative controls alone.

| Inventory | What an entry binds |
|---|---|
| [Catalog](catalog.tsv) | Stable component and result ID, output unit, domain, relation type, independently specified reference, absolute and relative budgets, and an executable change to the published formula. IDs on the same line share a specification. Each displayed occurrence is checked separately. |
| [Internal model](internal.tsv) | Rust source and function, hypotheses, reference calculation, tolerance with units, named proof where applicable, test and target fault. A target fault describes the intended sensitivity. Observed mutation outcomes are recorded separately. |
| [Rust mutations](mutants.tsv) | Exact source perturbation, associated contract and the test expected to fail. The runner uses a disposable copy and the locked build. A successful baseline and a named failing test are required for detection. |

The gate checks the set of catalog IDs in both directions, resolves each result through the Rust quantity API and verifies the declared unit against the exported header. It parses the **actual published expression** into arithmetic, comparisons, derivatives, integrals and branches. For each in-domain sample, both sides and the Rust result must agree with the reference. This also covers equations whose left side is a product or sum. The dimensional checker associates the water-film coefficient 320 with W/(m²·K). Angle and percentage conversions have separate scale tests. Unavailable readings are checked explicitly at ratio poles, before the first completed turn, with reversed wall temperatures and in the empty jacket.

The checker requires an inventory entry for each numerical function in the gas, combustion, thermal network, mechanism, kinematics, energy, dynamics and integrator modules. A short list of forwarding functions is explicit in the verifier. Changes to the individual terms of a function require review of its contracts. Compound balances have their scope stated in the inventory. The historical prescribed-angle CSV reference continues to run in the experiment crate.

## Physical and numerical domains

The intended assembly has a closed ideal-gas charge, common absolute pressure, a rigid slider-crank, unilateral nylon and stops, lumped thermal capacities and single-phase liquid water when filled. Calibration ranges and coupled clearances are enforced by `PhysicalParameters::validate`. Initial water temperatures span 274–368 K. Drainage carries signed sensible heat relative to ambient, and refill adds ambient-temperature water. The ideal Carnot comparison uses positive ordered reservoir temperatures. A measured transient lap includes gas and matrix storage.

The checkpoint acceptance range of `0.25*AMBIENT..=4000` K and 1,000–2,000,000 Pa is a numerical guard. A probe step and a gas-cell thermal time-scale condition further restrict admissible checkpoints. The numerical traces exercise selected states within these ranges. The physical assumptions above also require liquid water and plausible material properties. Prototype measurement, phase change, and the accuracy of fitted coefficients require separate evidence.

| Deterministic trace | Conditions and interval |
|---|---|
| Warm | Nominal 100 s preparation and sealing, kick, then 2,400 steps unloaded. Includes a measured lap. |
| Reverse | Calibrated footprint, wool mass and film coefficient, zero bed UA, 312 K initial water, quarter-turn position, negative speed, restricted inlet and brake. 160 steps. |
| Dry | Same calibrated assembly after drainage and extinction, 32 steps from rest. |
| Cooling | 330 K initial water, no wax, closed vents, zero bed UA and static friction holding bottom dead centre. 600 steps after sealing. |

Each step is 1/2400 s. Integrals use all endpoints, take their origin from the first reading and preserve the integration variable and direction. The first 33 point readings, every twentieth subsequent step and changes in lap readings enter the catalog comparisons. Solver inputs are deterministic. Separate tests cover forward and reverse elliptical paths with exact work ±πab, rocking across zero, non-nominal completed turns, signed water events, smooth midpoint order and localized contact, reversal and burnout. A manual shaft reposition starts a new comparison segment.

The [cooling reference](cooling.lua) integrates ten coordinates with 50 decimal digits and classical RK4. It uses the initial charge, geometry and capacities of the trace. Its pressure derivative and signed molar transfer follow from both open-cell first laws at fixed volume. It computes its own wall, matrix, bath, plume and wick derivatives. A second mesh at 1/4800 s must agree with the 1/2400 s reference to one tenth of each comparison budget. Free-shaft motion, active combustion and nonzero regenerator UA fall outside this trajectory reference.

## Error and evidence

Each catalog budget is `absolute + relative * abs(reference)`, in the output unit. The absolute floor covers cancellation near zero. The small relative budgets on algebraic rows cover f64 evaluations in different operation orders. For the derivative of guide length the reference uses a centered angular difference of 1e-5 rad. The integral budgets are finite-horizon acceptance criteria. For example, the displacer position budget allows 0.05 mm of accumulated endpoint quadrature error through tension changes. The velocity integral is checked in the first four smooth intervals with a 0.003 m/s floor. The independent interval gas-energy balance has a 0.1 mJ floor. Cycle budgets include interpolation of a crossing between instrument samples. These sampled budgets have no implication for arbitrary duration.

The report records maximum observed errors, sample counts, off-domain checks, numerical mutant witnesses, proof results, tool versions and platform. A contradiction in any local premise set fails the formal gate. Real-arithmetic proofs apply to the named specification and hypotheses. The Rust evidence consists of finite comparisons and mutation tests. Experimental validation has the explicit status `not_run`.

## CI and publication

| Trigger | Physical evidence required |
|---|---|
| Pull request | Every catalog and internal contract, both mutation inventories, local Z3 premise checks and negative controls, the independent cooling trajectory, the discovered native tests and both fuzz targets. Clang and cargo-fuzz each run 20,000 inputs per target. |
| Push to `main` and Monday at 04:17 UTC | The same checks, with 200,000 inputs per nightly fuzz target, plus generic cargo-mutants across the engine, cycle meter and derived quantities using workspace tests. |
| Manual workflow run | The same extended fuzz and mutation campaigns as a push to `main`. Running the validation workflow alone produces evidence. Running the Pages workflow on `main` also qualifies the site for deployment. |

Open the run summary in GitHub Actions to see the status of each audit. Each job checks its Git revision and records the SHA, run ID and attempt in `ci-audit.json`. The artifacts belong to that run and attempt.

- `validation-<sha>-<attempt>` contains the Cargo test inventory and log, per-equation results and tolerances, Z3 controls, physical mutant diagnostics, nightly fuzz evidence and browser and rendering reports. The manifest in `validation.json` records the source fingerprint and collected file hashes.
- `clang-fuzz-<sha>-<attempt>` contains the two Clang fuzz logs, seeds, final corpora and any crash inputs. Both fuzz backends record the command, tool versions, requested budget and number completed.
- The eight `physics-mutation-<sha>-<attempt>-shard-<index>` artifacts contain the generic mutation inventories, individual outcomes, logs and diffs. The Lua task lets cargo-mutants create its source copies in an external temporary directory. Every shard runs its baseline, compares the tested mutant identities with its inventory and keeps its results if another shard fails. The summary reports caught, missed, timed-out and unbuildable mutants separately. For each PR, the catalog and Rust physical mutation results are in `contracts.json`.

A missing required report, a stale attempt, an altered collected file or an incomplete campaign fails the audit. Failed jobs upload available diagnostics. Deployment consumes the named site artifact produced by the successful validation of the same revision. Add reduced command inputs to `tests/verification/fuzz/seeds.tsv` for replay in the native suite.
