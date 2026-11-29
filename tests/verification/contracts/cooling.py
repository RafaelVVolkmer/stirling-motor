"""An independent constant-volume reduction of the dynamic engine, integrated with RK4."""
from decimal import Decimal, localcontext

D = Decimal
VARIABLES = ("pressure", "hot_mol", "matrix", "matrix_cold", "hot_wall", "cold_wall",
             "jacket", "stand", "plume", "wick")
# Fixed acceptance budgets for the 0.25 s comparison in Pa, mol and K respectively.
BUDGETS = (2e-3, 5e-10, *([2e-5] * 8))


def cooling_reference(samples):
    trace = [r for r in samples if r["series"] == "cooling"]
    if not trace or trace[0]["step"] != 0 or trace[-1]["step"] != 600:
        raise ValueError("Incomplete cooling trajectory")
    first = trace[0]
    for r in trace:
        if (r["lit"] or r["inlet"] or not r["filled"] or abs(r["omega"]) > 1e-12
                or abs(r["vh"]-first["vh"]) + abs(r["vc"]-first["vc"]) > 1e-16):
            raise ValueError("Cooling trace left its fixed-geometry domain")

    with localcontext() as ctx:
        ctx.prec = 50

        def input_value(name):
            return D(str(first[name]))

        pi = D("3.1415926535897932384626433832795028841971693993751")
        vh, vc, n = map(input_value, ("vh", "vc", "moles"))
        hot_area, cold_area, t0 = map(input_value, ("hot_surface", "cold_surface", "ambient"))
        bore = ((hot_area-cold_area)/pi).sqrt()
        stand_radius = (bore+D("0.00012")) * D("1.187")/D("0.644")
        depth = input_value("bottom") * D("1.0503")/D("2.201")
        plume_cap = D("1.19")*pi*stand_radius**2*depth*1005
        stand_cap, hot_cap, bath_cap = map(input_value, ("stand_capacity", "hot_capacity", "bath_cap"))
        stand_area = stand_cap/(D("0.00022")*7850*490)
        cold_cap = cold_area*D("0.00012")*2700*900
        bed_cap = input_value("wool_mass")*245
        gas_r = D("8.314462618")
        hot_g, cold_g = (input_value("film")*area for area in (hot_area, cold_area))
        wall_g = 185*4*pi*bore*D("0.00012")/input_value("bottom")
        plume_g = 30*pi*bore*bore

        def surface_loss(temp, area, film):
            return area*(temp-t0)*(film + D("0.35")*D("5.670374419e-8")*(temp+t0)*(temp**2+t0**2))

        def rates(state):
            p, nh, mh, mc, hot, cold, bath, stand, plume, wick = state
            th, tc = p*vh/(nh*gas_r), p*vc/((n-nh)*gas_r)
            wh, wc = hot_g*(hot-th), cold_g*(cold-tc)
            fh, fc = D("0.035")*(mh-th), D("0.035")*(mc-tc)
            axial = D("0.025")*(mh-mc)
            # At fixed volumes and UA=0 the two open-cell first laws share dp/dt.
            # Subtract wall and film heat from dUh/dt to recover incoming enthalpy.
            dp = (wh+wc+fh+fc)/(D("2.5")*(vh+vc))
            enthalpy = D("2.5")*vh*dp-wh-fh
            dn = enthalpy/(D("3.5")*gas_r*(tc if enthalpy >= 0 else th))
            bridge, jacket = wall_g*(hot-cold), 320*cold_area*(cold-bath)
            support, base = D("0.09")*(stand-hot), plume_g*(plume-hot)
            plume_stand = 10*stand_area*(plume-stand)
            return (dp, dn, (-fh-axial)/bed_cap, (axial-fc)/bed_cap,
                    (base+support-bridge-surface_loss(hot, hot_area, 8)-wh)/hot_cap,
                    (bridge-jacket-wc)/cold_cap, (jacket-D("0.15")*(bath-t0))/bath_cap,
                    (plume_stand-support-surface_loss(stand, stand_area, 9))/stand_cap,
                    (-base-plume_stand)/plume_cap, -D("0.0045")*(wick-t0)/D("0.045"))

        def advance(state, h):
            def stage(k, dt):
                return tuple(y + dt*v for y, v in zip(state, k, strict=True))
            a = rates(state)
            b = rates(stage(a, h/2))
            c = rates(stage(b, h/2))
            d = rates(stage(c, h))
            return stage((u+2*v+2*w+x for u, v, w, x in zip(a,b,c,d, strict=True)), h/6)

        coarse = fine = tuple(map(input_value, VARIABLES))
        errors = dict.fromkeys(VARIABLES, 0.)
        refinement = dict.fromkeys(VARIABLES, 0.)
        previous = 0
        h = 1/D(2400)
        for r in trace:
            for _ in range(r["step"] - previous):
                coarse = advance(coarse, h)
                fine = advance(advance(fine, h/2), h/2)
            previous = r["step"]
            for name, budget, base, reference in zip(VARIABLES, BUDGETS, coarse, fine, strict=True):
                difference = abs(r[name]-float(reference))
                mesh_error = float(abs(reference-base))
                if difference > budget or mesh_error > budget/10:
                    raise ValueError(f"{name} at cooling step {previous}: Rust error {difference}, "
                                     f"reference mesh difference {mesh_error}, budget {budget}")
                errors[name] = max(errors[name], difference)
                refinement[name] = max(refinement[name], mesh_error)
    return dict(status="tested", precision_digits=50, reference_steps_s=["1/2400", "1/4800"],
                samples=len(trace), max_abs_error=errors, max_mesh_difference=refinement,
                absolute_budgets=dict(zip(VARIABLES, BUDGETS, strict=True)))
