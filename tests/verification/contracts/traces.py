"""Independent geometry, wall balances and quadratures for the current dynamic engine."""
import csv
from itertools import groupby
import math
import re

# Dimensional constants used by the reference balances (SI). The verification traces
# vary the calibration. Geometry constants below describe the fixed housing.
STEEL_CP = 490.0                 # J/(kg K)
WALL = 0.00012                   # m
WATER_FILM = 320.0               # W/(m² K)
SIGMA = 5.670374419e-8           # W/(m² K⁴)
SHEET = 0.00022                  # m
STEEL_DENSITY = 7850.0           # kg/m³


def derive(r):
    x = r["pinz"]
    z = r["piny"] - r["height"]
    dx = r["radius"] * math.cos(r["angle"])
    # Differentiate x² + z² = L² twice on the lower slider branch.
    dz = -x * dx / z
    dy = x - dz
    ddy = dx + (dx**2 - x**2 + dz**2) / z
    # Rebuild the upper rope path at neighboring angles (additive offsets cancel).
    def length(angle):
        s, c = math.sin(angle), math.cos(angle)
        y = r["axle_height"] - r["radius"]*c - math.sqrt(r["rod"]**2-(r["radius"]*s)**2)
        return y + math.hypot(r["central"]*c, r["axle_height"]+r["central"]*s-y)

    h = 1e-5
    floor_velocity = (length(r["angle"]+h)-length(r["angle"]-h)) * r["omega"] / (2*h)
    bore = math.sqrt((r["hot_surface"]-r["cold_surface"])/math.pi)
    stand_area = r["stand_capacity"] / (STEEL_CP * SHEET * STEEL_DENSITY)

    def loss(area, film, temp):
        t0 = r["ambient"]
        # Factor the fourth-power difference to avoid cancellation near ambient.
        return area * (temp-t0) * (film + 0.35*SIGMA*(temp+t0)*(temp*temp+t0*t0))

    support_base = 0.09 * (r["stand"]-r["hot_wall"])
    bridge = 185 * math.tau * bore * WALL / (r["bottom"]/2) * (r["hot_wall"]-r["cold_wall"])
    wall = r["base_input"]+support_base-bridge-loss(r["hot_surface"], 8, r["hot_wall"])-r["hot_heat"]
    stand = 10*stand_area*(r["plume"]-r["stand"])-loss(stand_area, 9, r["stand"])-support_base
    thermal_limit = r["burn_limit"] * max(0, min(1, (r["wick"]-400)/120))
    r.update(pi=math.pi, tau=math.tau, jacobian=dy, curvature=ddy,
             gauge_force=(r["pressure"]-r["atm"])*math.pi*r["capradius"]**2,
             floor_velocity=floor_velocity, bed_capacity=r["wool_mass"]*STEEL_CP/2,
             wall_net=wall, stand_net=stand, water_film=WATER_FILM,
             burning=min(thermal_limit, r["air"]*0.232/3.46) if r["lit"] else 0)
    r["derivative", "floor", "time"] = floor_velocity


def read_traces(stream, integrals):
    data = csv.reader(stream)
    header = next(data)
    if header[:2] != ["series", "step"]:
        raise ValueError("Missing series and step columns")
    fields = [re.fullmatch(r"([a-z_]+) \[(.+)\]", item).groups() for item in header[2:]]
    units = dict(fields)
    if len(units) != len(fields):
        raise ValueError("Duplicate quantity in trace header")
    expected = {"warm": 2400, "reverse": 160, "dry": 32, "cooling": 600}
    observed = {}
    samples = []
    for series, rows in groupby(data, lambda row: row[0]):
        if series in observed:
            raise ValueError(f"Repeated trajectory {series}")
        initial = previous = None
        total = dict.fromkeys(integrals, 0.)
        anchor = completed = None
        unwrapped = 0.
        for i, row in enumerate(rows):
            if int(row[1]) != i:
                raise ValueError(f"{series}: missing solver step {i}")
            observed[series] = i
            r = {key: float(v) if v else None for (key, _), v in zip(fields, row[2:], strict=True)}
            if any(v is not None and not math.isfinite(v) for v in r.values()):
                raise ValueError(f"{series} step {i}: nonfinite reading")
            for name in ("rod", "radius", "inertia", "wool_mass", "moving_mass", "gas_r",
                         "hot_mol", "cold_mol", "vh", "vc", "pressure", "hot_gas", "cold_gas",
                         "matrix", "matrix_cold", "hot_wall", "cold_wall", "film", "bath_cap"):
                if not r[name] > 0:
                    raise ValueError(f"{series} step {i}: expected positive {name}")
            if not (0 <= r["inlet"] <= 1 and 0 <= r["brake_coeff"] <= 0.0015
                    and r["wax"] >= 0 and abs(r["pinz"]) < r["rod"]):
                raise ValueError(f"{series} step {i}: inadmissible controls or geometry")
            derive(r)
            if initial is None:
                initial = r.copy()
                if r["angle"] == 0:
                    anchor = (0, 0., 0.)
            else:
                dt = r["time"] - previous["time"]
                if abs(dt - 1/2400) >= 1e-13:
                    raise ValueError(f"{series} step {i}: invalid physical interval {dt}")
                travel = math.remainder(r["angle"] - previous["angle"], math.tau)
                unwrapped += travel
                # Locate crossings in continuous angle, independently of the meter's
                # wrapped-angle test. Split trapezoids at the interpolated crossing.
                before = initial["angle"] + previous["unwrapped"]
                after = initial["angle"] + unwrapped
                turn_a, turn_b = math.floor(before/math.tau), math.floor(after/math.tau)
                if turn_a != turn_b:
                    turn = max(turn_a, turn_b)
                    f = (turn*math.tau-before)/travel
                    def partial(y, x):
                        value = previous[y] + f*(r[y]-previous[y])/2
                        return total[y, x] + value*f*(r[x]-previous[x])
                    work, hot = partial("pressure", "volume"), partial("hot_heat", "time")
                    if anchor is not None and anchor[0] != turn:
                        completed = (work-anchor[1], hot-anchor[2])
                    anchor = (turn, work, hot)
                for y, x in total:
                    total[y, x] += (previous[y]+r[y])*(r[x]-previous[x])/2
            r.update({("initial", name): value for name, value in initial.items() if isinstance(name, str)})
            r.update({("integral", y, x): value for (y, x), value in total.items()})
            r["unwrapped"] = unwrapped
            r["pv_lap"], r["hot_lap"] = completed or (None, None)
            r["series"], r["step"] = series, i
            # Integrate every solver step. Thin the algebraic comparisons after
            # startup while retaining endpoints and each new meter observation.
            if i <= 32 or i % 20 == 0 or r["lap_work"] != previous["lap_work"]:
                samples.append(r)
            previous = r
    if observed != expected:
        raise ValueError(f"Incomplete trace horizons: {observed}, expected {expected}")
    return units, samples
