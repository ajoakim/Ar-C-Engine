#!/usr/bin/env python3
"""Writes apps/village-demo/assets/tour_street.ron, the acceptance walk of the village redesign
(docs/village-redesign/04-build-plan.md): about 150 keys along the whole route at 1.7 m eye height.
The route is the town as laid out in `world.rs` (bridge, south road, square, north street to the
church, west street to the gate, the lane to the mill, the two back lanes). Run from the repo root."""
import math

PI = math.pi

def bend(x):
    return 3.2 * math.sin(PI * (x + 20.0) / 46.0) if -66.0 <= x < -20.0 else 0.0

def bend_x(z):
    if -37.0 <= z < -12.0:
        return 2.0 * math.sin(PI * (z + 37.0) / 25.0)
    if 12.0 <= z < 56.0:
        return -2.2 * math.sin(PI * (z - 12.0) / 44.0)
    return 0.0

def river_z(x):
    return 74.0 + 3.5 * math.sin(x * 0.028) + 1.2 * math.sin(x * 0.07 + 1.0)

def line(a, b, n):
    return [(a[0] + (b[0] - a[0]) * i / n, a[1] + (b[1] - a[1]) * i / n) for i in range(n)]

route = []  # (x, z, absolute_height_or_None)
# Bridge: deck 3.12 m above the water, eye 1.7 above it, from the south end northwards.
bz = river_z(0.0)
for p in line((0.0, bz + 14.0), (0.0, bz - 14.0), 6):
    route.append((p[0], p[1], 3.12 + 1.7))
# South road from the gate to the square.
for z in range(57, 10, -4):
    route.append((bend_x(z), float(z), None))
# The square: round the fountain, past the stalls, in front of the Rathaus.
for p in [(0, 8), (-4, 5), (-7, 1), (-6, -4), (-3, -7), (2, -7), (6, -4), (7, 2), (4, 6)]:
    route.append((p[0], p[1], None))
# North street to the church and back.
# Where the street swings east the east row's corners come within 1 m of the centre line (frame
# 035 grazed a blank side wall): walk the west side of the swing.
north = [(4.0 + bend_x(float(z)) - 0.9 * max(0.0, math.sin(PI * (z + 37.0) / 25.0)), float(z))
         for z in range(-12, -37, -4)]
route += [(x, z, None) for x, z in north]
route += [(x, z, None) for x, z in reversed(north[:-1])]
# West street to the gate and back.
west = [(float(x), bend(float(x))) for x in range(-14, -62, -4)]
route += [(x, z, None) for x, z in west]
route += [(x, z, None) for x, z in reversed(west[:-1])]
# Lane to the mill and back.
lane = [(-13.2, 14.6), (-18.0, 25.0), (-23.0, 36.0), (-24.0, 44.0), (-25.0, 52.5)]
pts = []
for a, b in zip(lane, lane[1:]):
    n = max(1, round(math.hypot(b[0] - a[0], b[1] - a[1]) / 4.0))
    if a == lane[0]:
        n = 4  # the start moved 1.4 m off the house corner: keep the frame count and numbering
    pts += line(a, b, n)
route += [(x, z, None) for x, z in pts]
route += [(x, z, None) for x, z in reversed(pts[:-1])]
# The two back lanes.
# The east lane is eight near-identical dolly keys down one straight: every key there takes its own
# lateral offset and yaw (fixlist3 item 7), so the leg reads as a walk and not a copy. The eye stays
# at 1.7 m: the acceptance walk is a walk at eye height (tests/street_acceptance.rs).
VARY = [(0.0, 1.7, 0.0), (-1.1, 1.7, 9.0), (0.9, 1.7, -11.0), (-0.6, 1.7, 14.0),
        (1.2, 1.7, -8.0), (-1.2, 1.7, 12.0), (0.7, 1.7, -14.0), (-0.9, 1.7, 6.0)]
vary = {}  # route index -> (lateral offset in z, eye height, yaw in degrees)
for a, b in [((16.0, 36.0), (54.0, 36.0)), ((20.0, -27.0), (54.0, -27.0)), ((-24.0, 36.0), (-62.0, 36.0))]:
    n = round(math.hypot(b[0] - a[0], b[1] - a[1]) / 4.5)
    if a == (16.0, 36.0):
        vary.update({len(route) + i: VARY[i % len(VARY)] for i in range(n)})
    route += [(x, z, None) for x, z in line(a, b, n)]

keys = []
t = 0.0
for i, (x, z, h) in enumerate(route):
    j = min(i + 1, len(route) - 1)
    k = i if j == i else j
    dx, dz = route[k][0] - x, route[k][1] - z
    if i == len(route) - 1 or math.hypot(dx, dz) < 1e-6:
        dx, dz = x - route[i - 1][0], z - route[i - 1][1]
    d = math.hypot(dx, dz)
    if d > 30.0:  # a jump between legs: look back along the previous heading
        dx, dz = x - route[i - 1][0], z - route[i - 1][1]
        d = math.hypot(dx, dz)
    ux, uz = dx / max(d, 1e-6), dz / max(d, 1e-6)
    if i > 0:
        t += max(0.02, math.hypot(x - route[i - 1][0], z - route[i - 1][1]) / 1.4)
    bx, bz = ux, uz  # the heading along the route, for the side looks
    lat, hgt, yaw = vary.get(i, (0.0, 1.7, 0.0))
    c, sn = math.cos(math.radians(yaw)), math.sin(math.radians(yaw))
    ux, uz = ux * c - uz * sn, ux * sn + uz * c
    z += lat
    ground = h is None
    ey = hgt if ground else h
    ty = hgt - 0.2 if ground else h - 0.2
    keys.append((t, (x, ey, z), (x + ux * 9.0, ty, z + uz * 9.0), ground))
    # Every third forward key a look to the side (a facade within 3 m of the lens).
    if i % 3 == 1 and ground and abs(x) < 80:
        s = 1.0 if (i // 3) % 2 == 0 else -1.0
        t += 0.02
        eh, reach, dy = hgt, 3.0, 0.1
        if (round(x, 1), round(z, 1)) == (-14.4, 17.2) and bz * s > 0:  # the glance west
            # At the mill lane's meadow the glance sat in the grass with nothing to look at
            # (fixlist3 item 7): keep the walking eye and look up across it at the houses beyond.
            eh, reach, dy = 1.7, 12.0, -0.9
        keys.append((t, (x, eh, z), (x - bz * reach * s, eh - dy, z + bx * reach * s), True))

out = ["// The acceptance walk of the village redesign (generated by scripts/gen_tour_street.py).",
       "// 1.7 m eye height, about 1.4 m/s, the whole route; render with --tour-frames at 1920x1080.",
       "(", "    repeat: false,", "    linear: true,", "    keys: ["]
for t, e, g, gr in keys:
    out.append("        (t: %.2f, eye: (%.2f, %.2f, %.2f), target: (%.2f, %.2f, %.2f), ground: %s)," %
               (t, *e, *g, "true" if gr else "false"))
out += ["    ],", ")"]
open("apps/village-demo/assets/tour_street.ron", "w", newline="\n").write("\n".join(out) + "\n")
print(len(keys), "keys,", round(t), "s")
