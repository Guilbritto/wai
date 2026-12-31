import { CatmullRomCurve3, Vector3 } from 'three'
import { ParametricGeometry } from 'three/addons/geometries/ParametricGeometry.js'
import { writeFileSync } from 'node:fs'
type Style = 'glass' | 'satin'

type Point = [number, number, number]
type Surface = (u: number, v: number, out: Vector3) => void
const { sin, cos, PI, pow, abs } = Math
const signed = (x: number, e: number) => Math.sign(x) * pow(abs(x), e)
const tau = PI * 2

// Closed profile of Atlas. A soft indentation along the right edge
// and a sloped crown keep the outline distinct even at 24px.
const rimPoints: Point[] = [
  [0.93, -0.18, 0],
  [0.85, 0.2, 0],
  [0.86, 0.63, 0],
  [0.8, 0.86, 0],
  [0.65, 0.95, 0],
  [0.35, 0.91, 0],
  [-0.17, 0.7, 0],
  [-0.66, 0.43, 0],
  [-0.89, 0.18, 0],
  [-0.96, -0.05, 0],
  [-0.87, -0.23, 0],
  [-0.65, -0.53, 0],
  [-0.42, -0.83, 0],
  [-0.2, -0.93, 0],
  [0.02, -0.88, 0],
  [0.42, -0.65, 0],
  [0.84, -0.46, 0],
]
const crown = new CatmullRomCurve3(
  rimPoints.map((x) => new Vector3(...x)),
  true,
)
const radius = (latitude: number) => Math.cos(latitude) * (0.99 + 0.078 * Math.sin(latitude) ** 2)

// Superellipsoids with a varying equatorial radius. The crown on the droplet
// pulls both the front and back surfaces with it.
function glass(shape: number): Surface {
  return (u, v, p) => {
    const t = tau * u,
      l = (v - 0.5) * PI
    const e = [0.63, 0.83, 0.95, 0.53, 0.66][shape]
    let x = signed(cos(t), e) * signed(cos(l), 0.78)
    let y = signed(sin(t), e) * signed(cos(l), 0.78)
    let z = 0.64 * signed(sin(l), 0.88)
    const a = [0.39, 0.02, 0.05, -0.12, PI / 4][shape]
    switch (shape) {
      case 0: {
        crown.getPoint(u, p)
        const r = radius(l)
        const h = 0.64 * sin(l)
        p.set(p.x * r, p.y * r, h * (1 + 0.12 * p.y * r - 0.085 * p.x * r))
        return
      }
      case 1: {
        const r = 0.95 - 0.185 * cos(4 * t) * cos(l) ** 2 + 0.048 * sin(t)
        x *= r
        y *= r
        z += 0.09 * x * y
        break
      }
      case 2: {
        const r = 0.91 - 0.123 * sin(3 * t) * cos(l) ** 2
        x *= r * 1.04
        y = y * r + 0.085
        break
      }
      case 3:
        x = x * 0.92 + 0.05 * y
        y = y * 0.89 + 0.02 * cos(4 * x)
        break
      case 4:
        x *= 0.83
        y *= 0.83
        break
    }
    p.set(x * cos(a) - y * sin(a), x * sin(a) + y * cos(a), z)
  }
}

// Each selvage follows a separate spline in space. The curved loft in between
// gives the cloth enough volume to turn independently of the shaded lining.
function fold(a: Point[], b: Point[], height: number, pleat = 0): Surface {
  const edge = (points: Point[]) =>
    new CatmullRomCurve3(
      points.map((x) => new Vector3(...x)),
      false,
      'catmullrom',
      0.52,
    )
  const low = edge(a),
    high = edge(b),
    other = new Vector3()
  return (u, v, p) => {
    low.getPoint(u, p)
    high.getPoint(u, other)
    p.lerp(other, v)
    const k = sin(PI * v) * sin(PI * u)
    p.z += k * height + pleat * sin(PI * u * 3.4 + v) * k
    p.y += 0.07 * sin(PI * u * 2 + 0.5) * k
  }
}
function lining(rx: number, ry: number, x: number, y: number, z: number): Surface {
  return (u, v, p) => {
    const a = u * tau,
      b = (v - 0.5) * PI
    p.set(x + rx * cos(a) * cos(b), y + ry * sin(a) * cos(b), z + 0.17 * sin(b))
  }
}
const hood = [
  lining(0.735, 0.445, 0.04, 0.037, -0.11),
  // Turn the underside of the cowl back around the lining.
  fold(
    [
      [-0.98, -0.18, 0.075],
      [-0.97, -0.37, -0.08],
      [-0.76, -0.55, -0.1],
      [-0.48, -0.61, -0.2],
      [0.24, -0.54, -0.31],
      [0.76, -0.21, -0.27],
      [0.94, 0.05, -0.1],
      [0.955, 0.33, 0.07],
      [0.81, 0.54, 0.22],
    ],
    [
      [-0.98, -0.18, 0.075],
      [-0.86, 0.02, 0.05],
      [-0.67, 0.27, -0.03],
      [-0.31, 0.42, -0.22],
      [0.24, 0.5, -0.31],
      [0.41, 0.48, -0.13],
      [0.56, 0.59, 0.05],
      [0.73, 0.63, 0.11],
      [0.81, 0.54, 0.22],
    ],
    -0.11,
  ),
  fold(
    [
      [-0.98, -0.18, 0.075],
      [-0.81, -0.04, 0.32],
      [-0.48, 0.008, 0.42],
      [-0.13, 0.1, 0.5],
      [0.24, 0.32, 0.5],
      [0.63, 0.54, 0.31],
      [0.81, 0.54, 0.22],
      [0.955, 0.33, 0.07],
    ],
    [
      [-0.98, -0.18, 0.075],
      [-0.8, 0.25, 0.05],
      [-0.56, 0.52, 0.09],
      [-0.09, 0.6, 0.13],
      [0.21, 0.91, 0.17],
      [0.54, 0.96, 0.18],
      [0.76, 0.73, 0.23],
      [0.955, 0.33, 0.07],
    ],
    0.29,
    0.105,
  ),
  // The two lower panels share their rolled hem at the left.
  fold(
    [
      [-0.67, -0.83, 0.08],
      [-0.58, -0.965, -0.015],
      [-0.41, -0.96, -0.15],
      [-0.13, -0.77, -0.16],
      [0.33, -0.54, -0.2],
      [0.66, -0.41, -0.12],
      [0.83, -0.27, 0.025],
    ],
    [
      [-0.67, -0.83, 0.08],
      [-0.55, -0.47, 0.01],
      [-0.25, -0.38, -0.08],
      [0.16, -0.36, -0.1],
      [0.51, -0.31, -0.05],
      [0.7, -0.16, -0.07],
      [0.845, -0.253, 0.035],
    ],
    0.1,
  ),
  fold(
    [
      [-0.67, -0.83, 0.08],
      [-0.57, -0.65, 0.25],
      [-0.28, -0.51, 0.41],
      [0.08, -0.455, 0.43],
      [0.46, -0.46, 0.34],
      [0.7, -0.388, 0.2],
      [0.845, -0.253, 0.035],
    ],
    [
      [-0.67, -0.83, 0.08],
      [-0.73, -0.46, 0.2],
      [-0.58, -0.1, 0.36],
      [-0.21, 0.0, 0.47],
      [0.18, -0.078, 0.49],
      [0.705, -0.289, 0.19],
      [0.845, -0.253, 0.035],
    ],
    0.275,
    0.062,
  ),
]
function satin(shape: number): Surface[] {
  if (shape === 0) return hood
  if (shape === 2)
    return [
      lining(0.62, 0.47, 0, 0.02, -0.25),
      (u, v, p) => {
        const a = tau * u,
          r = 0.68 + 0.22 * cos(PI * v),
          depth = 0.44 * sin(PI * v)
        p.set(0.93 * r * cos(a), 1.14 * r * sin(a), depth + 0.35 * sin(2 * a + 0.7))
        p.applyAxisAngle(axis, -0.57)
      },
      (u, v, p) => {
        const a = tau * u,
          r = 0.69 + 0.22 * cos(PI * v)
        p.set(0.93 * r * cos(a), 1.14 * r * sin(a), -0.42 * sin(PI * v) + 0.35 * sin(2 * a + 0.7))
        p.applyAxisAngle(axis, -0.57)
      },
    ]
  if (shape === 4)
    return [
      lining(0.78, 0.29, 0, -0.236, -0.18),
      fold(
        [
          [-0.91, -0.53, 0.01],
          [-0.49, -0.63, -0.08],
          [0.2, -0.597, -0.17],
          [0.8, -0.41, -0.09],
          [0.92, -0.32, 0],
        ],
        [
          [-0.91, -0.53, 0.01],
          [-0.6, -0.2, -0.11],
          [0.14, -0.17, -0.33],
          [0.69, -0.21, -0.12],
          [0.92, -0.32, 0],
        ],
        0.04,
      ),
      fold(
        [
          [-0.91, -0.53, 0.01],
          [-0.63, -0.15, 0.22],
          [-0.11, 0.01, 0.39],
          [0.47, 0.075, 0.43],
          [0.92, -0.32, 0],
        ],
        [
          [-0.91, -0.53, 0.01],
          [-0.58, 0.3, 0.03],
          [-0.08, 0.88, 0.085],
          [0.52, 0.32, -0.02],
          [0.92, -0.32, 0],
        ],
        0.39,
        0.11,
      ),
    ]
  if (shape === 3)
    return [
      lining(0.7, 0.396, 0.025, -0.024, -0.12),
      fold(
        [
          [-0.98, -0.32, -0.1],
          [-0.56, 0.112, 0.16],
          [0.0, 0.225, 0.3],
          [0.49, 0.27, 0.45],
          [0.97, -0.09, 0],
        ],
        [
          [-0.98, -0.32, -0.1],
          [-0.49, 0.82, 0.01],
          [0.08, 0.45, 0.1],
          [0.73, 0.674, 0.22],
          [0.97, -0.09, 0],
        ],
        0.35,
        0.22,
      ),
      fold(
        [
          [-0.98, -0.32, -0.1],
          [-0.41, -0.4, 0.35],
          [0.05, -0.75, 0.01],
          [0.54, -0.44, 0.25],
          [0.97, -0.09, 0],
        ],
        [
          [-0.98, -0.32, -0.1],
          [-0.43, -0.22, 0.39],
          [0.05, -0.27, 0.53],
          [0.53, -0.145, 0.59],
          [0.97, -0.09, 0],
        ],
        0.17,
        0.2,
      ),
    ]
  return [
    lining(0.625, 0.444, 0.065, -0.012, -0.13),
    ...Array.from({ length: 4 }, (_, i) => {
      const arc = fold(
        [
          [-0.67, -0.62, 0.12],
          [-0.5, -0.23, 0.41],
          [-0.22, 0.19, 0.49],
          [0.13, 0.34, 0.31],
          [0.69, 0.16, -0.09],
        ],
        [
          [-0.67, -0.62, 0.12],
          [-0.85, 0.15, 0.25],
          [-0.56, 0.71, 0.21],
          [0.12, 0.72, 0.19],
          [0.69, 0.16, -0.09],
        ],
        0.25,
        0.08,
      )
      return (u: number, v: number, p: Vector3) => {
        arc(u, v, p)
        p.applyAxisAngle(axis, (i - 1.8) * 0.42)
        p.z += i * 0.215 - 0.13
      }
    }),
    fold(
      [
        [-0.8, -0.39, 0.22],
        [-0.42, -0.73, 0.18],
        [0.15, -0.81, 0.31],
        [0.63, -0.62, 0.17],
        [0.81, -0.09, 0],
      ],
      [
        [-0.8, -0.39, 0.22],
        [-0.42, -0.31, 0.42],
        [0.1, -0.37, 0.35],
        [0.52, -0.34, 0.36],
        [0.81, -0.09, 0],
      ],
      0.23,
    ),
  ]
}
const axis = new Vector3(0, 0, 1)
export const eyesAt: Record<Style, Point[]> = {
  glass: [
    [0.306, 0.181, 0.66],
    [0.04, 0.09, 0.69],
    [0, 0.0, 0.65],
    [0.08, 0.09, 0.66],
    [0.04, 0.06, 0.67],
  ],
  satin: [
    [0.365, 0.137, 0.3],
    [0.15, -0.037, 0.31],
    [0, 0.01, 0.21],
    [0.018, 0.014, 0.32],
    [0.11, -0.229, 0.24],
  ],
}
// Bake the reference geometry once, with per-vertex normals for native lighting.
// Run with Three.js 0.187 and Node with TS stripping. No runtime dependency.
const values: number[] = []
const pack = (x: number) => values.push(Math.round(x * 16384))
for (const style of ['glass', 'satin'] as const) {
  for (const [shape, eyes] of eyesAt[style].entries()) {
    const surfaces = style === 'glass' ? [glass(shape)] : satin(shape)
    values.push(surfaces.length)
    eyes.forEach(pack)
    for (const surface of surfaces) {
      const mesh = new ParametricGeometry(surface, 64, 32)
      for (let i = 0; i < mesh.attributes.position.count; i++) {
        for (const attr of [mesh.attributes.position, mesh.attributes.normal]) {
          pack(attr.getX(i))
          pack(attr.getY(i))
          pack(attr.getZ(i))
        }
      }
    }
  }
}
const bytes = Buffer.alloc(values.length * 2)
values.forEach((x, i) => bytes.writeInt16LE(x, i * 2))
writeFileSync(process.argv[2] ?? 'mesh.bin', bytes)
