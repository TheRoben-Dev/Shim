/**
 * Little pictures of the shapes and templates, for the tiles that add them.
 * Each is a few flat faces in an isometric view, lit like the viewport (bright
 * top, mid left, shaded right), so a tile shows what will land on the plate.
 */

/** 0 top, 1 left, 2 right, 3 an opening, 4 the outline of something cut away. */
export type Tone = 0 | 1 | 2 | 3 | 4;
export interface Face {
  d: string;
  tone: Tone;
}
export interface Picture {
  viewBox: string;
  faces: Face[];
}

type P2 = [number, number];
type P3 = [number, number, number];
type Raw = { pts: P2[]; tone: Tone };

const iso = ([x, y, z]: P3): P2 => [(x - y) * 0.866, (x + y) * 0.5 - z];

const poly = (tone: Tone, ...pts: P3[]): Raw => ({ pts: pts.map(iso), tone });

/** The three faces of a box that can be seen: from (x, y, z), sized w × d × h. */
const box = (x: number, y: number, z: number, w: number, d: number, h: number): Raw[] => [
  poly(1, [x, y + d, z], [x + w, y + d, z], [x + w, y + d, z + h], [x, y + d, z + h]),
  poly(2, [x + w, y, z], [x + w, y + d, z], [x + w, y + d, z + h], [x + w, y, z + h]),
  poly(0, [x, y, z + h], [x + w, y, z + h], [x + w, y + d, z + h], [x, y + d, z + h]),
];

const STEPS = 48;
const arc = (x: number, y: number, z: number, r: number, from: number, to: number): P3[] =>
  Array.from({ length: STEPS + 1 }, (_, i) => {
    const a = ((from + ((to - from) * i) / STEPS) * Math.PI) / 180;
    return [x + r * Math.cos(a), y + r * Math.sin(a), z];
  });

const disc = (tone: Tone, x: number, y: number, z: number, r: number) => poly(tone, ...arc(x, y, z, r, 0, 360));

/** The side of a cone or cylinder that faces us, split where the light turns. */
const side = (x: number, y: number, z: number, r: number, h: number, top = r): Raw[] => [
  poly(1, ...arc(x, y, z, r, 45, 135), ...arc(x, y, z + h, top, 135, 45)),
  poly(2, ...arc(x, y, z, r, -45, 45), ...arc(x, y, z + h, top, 45, -45)),
];

const cylinder = (x: number, y: number, z: number, r: number, h: number): Raw[] => [...side(x, y, z, r, h), disc(0, x, y, z + h, r)];

const circle = (tone: Tone, cx: number, cy: number, r: number, from = 0, to = 360): Raw => ({
  pts: arc(cx, cy, 0, r, from, to).map(([x, y]) => [x, y]),
  tone,
});

const PICTURES: Record<string, Raw[]> = {
  box: box(0, 0, 0, 20, 20, 20),
  cylinder: cylinder(0, 0, 0, 11, 21),
  sphere: [circle(1, 0, 0, 15), { pts: [...circle(2, 0, 0, 15, -52, 112).pts, ...circle(2, -5, -4, 15.2, 88, -28).pts], tone: 2 }, circle(0, -5, -6, 4.5)],
  cone: side(0, 0, 0, 12, 25, 0),
  wedge: [
    poly(1, [0, 20, 0], [24, 20, 0], [24, 20, 17]),
    poly(2, [24, 0, 0], [24, 20, 0], [24, 20, 17], [24, 0, 17]),
    poly(0, [0, 0, 0], [24, 0, 17], [24, 20, 17], [0, 20, 0]),
  ],
  tube: [...cylinder(0, 0, 0, 12, 19), disc(3, 0, 0, 19, 7)],
  text: [
    // A standing T, thick enough to read as solid.
    poly(2, [14, 0, 0], [14, 5, 0], [14, 5, 17], [14, 0, 17]),
    poly(1, [8, 5, 0], [14, 5, 0], [14, 5, 17], [8, 5, 17]),
    ...box(0, 0, 17, 22, 5, 6),
  ],
  hole: [...box(0, 0, 0, 22, 22, 9), disc(3, 11, 11, 9, 6.5), poly(4, ...arc(11, 11, 25, 6.5, 0, 360)), poly(4, [6.4, 15.6, 9], [6.4, 15.6, 25]), poly(4, [15.6, 6.4, 9], [15.6, 6.4, 25])],
  extrude: [...box(0, 0, 0, 22, 22, 7), ...box(5, 5, 7, 12, 12, 9)],
  mesh: [
    poly(1, [0, 20, 0], [20, 20, 0], [10, 10, 24]),
    poly(2, [20, 0, 0], [20, 20, 0], [10, 10, 24]),
  ],
  shape: [
    poly(1, [0, 20, 0], [22, 20, 0], [22, 20, 9], [0, 20, 18]),
    poly(2, [22, 0, 0], [22, 20, 0], [22, 20, 9], [22, 0, 9]),
    poly(0, [0, 0, 18], [22, 0, 9], [22, 20, 9], [0, 20, 18]),
  ],
  boxLid: [
    ...box(0, 0, 0, 30, 22, 13),
    poly(3, [2.5, 2.5, 13], [27.5, 2.5, 13], [27.5, 19.5, 13], [2.5, 19.5, 13]),
    ...box(0, 0, 24, 30, 22, 4),
  ],
  gridfinityBin: [
    ...box(2, 2, 0, 15, 17, 4),
    ...box(21, 2, 0, 15, 17, 4),
    ...box(0, 0, 4, 38, 21, 15),
    poly(3, [2.5, 2.5, 19], [35.5, 2.5, 19], [35.5, 18.5, 19], [2.5, 18.5, 19]),
  ],
  gridfinityBaseplate: [
    ...box(0, 0, 0, 34, 34, 4),
    ...[0, 1, 2].flatMap((i) =>
      [0, 1, 2].map((j) => {
        const [x, y] = [2 + i * 10.5, 2 + j * 10.5];
        return poly(3, [x, y, 4], [x + 9, y, 4], [x + 9, y + 9, 4], [x, y + 9, 4]);
      }),
    ),
  ],
  bracket: [...box(0, 0, 0, 22, 4, 26), ...box(0, 4, 0, 22, 20, 4), disc(3, 11, 15, 4, 4)],
  wallHook: [...box(0, 0, 0, 4, 12, 30), ...box(4, 0, 0, 16, 12, 4), ...box(20, 0, 0, 4, 12, 13)],
  cableClip: [...box(-26, -5, 0, 18, 10, 9), ...cylinder(0, 0, 0, 12, 9), disc(3, 0, 0, 9, 7.5), poly(0, [4, -3, 9], [13, -3, 9], [13, 3, 9], [4, 3, 9])],
  fanMount: [...box(0, 0, 0, 34, 34, 4), disc(3, 17, 17, 4, 12.5), ...[4, 30].flatMap((x) => [4, 30].map((y) => disc(3, x, y, 4, 1.8)))],
  stand: [
    poly(2, [10, 0, 4], [10, 22, 4], [3, 22, 32], [3, 0, 32]),
    poly(1, [6, 22, 4], [10, 22, 4], [3, 22, 32], [-1, 22, 32]),
    poly(0, [-1, 0, 32], [3, 0, 32], [3, 22, 32], [-1, 22, 32]),
    ...box(0, 0, 0, 30, 22, 4),
    ...box(26, 0, 4, 4, 22, 6),
  ],
};
// The cable clip opens to the side: the gap is drawn in the opening's tone.
PICTURES.cableClip[PICTURES.cableClip.length - 1].tone = 3;
// The stand's back rises from the base, so it is painted after it.
PICTURES.stand = [...PICTURES.stand.slice(3, 6), ...PICTURES.stand.slice(0, 3), ...PICTURES.stand.slice(6)];

const n = (v: number) => +v.toFixed(2);

function draw(raw: Raw[]): Picture {
  const all = raw.flatMap((r) => r.pts);
  const xs = all.map((p) => p[0]);
  const ys = all.map((p) => p[1]);
  const [x0, y0] = [Math.min(...xs), Math.min(...ys)];
  const [w, h] = [Math.max(...xs) - x0, Math.max(...ys) - y0];
  return {
    viewBox: [x0 - 1, y0 - 1, w + 2, h + 2].map(n).join(" "),
    faces: raw.map((r) => ({ tone: r.tone, d: `M${r.pts.map((p) => p.map(n).join(" ")).join("L")}${r.pts.length > 2 ? "Z" : ""}` })),
  };
}

const cache = new Map<string, Picture>();

/** The picture for a feature kind or a template name. */
export function pictureOf(name: string): Picture {
  let p = cache.get(name);
  if (!p) cache.set(name, (p = draw(PICTURES[name] ?? PICTURES.box)));
  return p;
}

export const hasPicture = (name: string) => name in PICTURES;
