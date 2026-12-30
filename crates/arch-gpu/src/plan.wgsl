// Zeichnet Strecken, Flächen und Buchstaben eines Plans.
// Weltkoordinaten kommen in zwei Teilen (hoch, tief) und werden erst relativ zur Bildmitte zusammengezählt,
// damit auch Landeskoordinaten bei starker Vergrösserung ruhig stehen.

struct View {
    center: vec4<f32>,   // hoch.xy, tief.xy
    size: vec2<f32>,     // Bildpunkte
    k: f32,              // Bildpunkte pro Einheit
    dp: f32,             // Bildpunkte pro logischem Punkt
    dark: u32,
    weights: u32,
    fine_arcs: u32,
    pad: u32,
};

@group(0) @binding(0) var<uniform> view: View;
@group(0) @binding(1) var layers: texture_2d<u32>;
@group(0) @binding(2) var dashes: texture_2d<f32>;

struct Out {
    @builtin(position) pos: vec4<f32>,
    @location(0) @interpolate(flat) color: vec4<f32>,
    @location(1) st: vec2<f32>,                       // entlang, quer in Bildpunkten
    @location(2) @interpolate(flat) shape: vec4<f32>, // Länge, halbe Breite, Strichphase, Art (0 Fläche, 1 Strecke)
    @location(3) @interpolate(flat) dash: vec2<f32>,  // Zeile, Bildpunkte pro Einheit
};

fn hidden() -> Out {
    var o: Out;
    o.pos = vec4<f32>(2.0, 2.0, 2.0, 1.0);
    return o;
}

fn shown(layer: u32) -> bool {
    return textureLoad(layers, vec2<i32>(i32(layer & 255u), i32(layer >> 8u)), 0).r != 0u;
}

// Welt → Bildpunkte, Ursprung in der Mitte, y nach oben
fn px(p: vec4<f32>) -> vec2<f32> {
    let hi = p.xy - view.center.xy;
    let lo = p.zw - view.center.zw;
    return (hi + lo) * view.k;
}

fn clip(p: vec2<f32>) -> vec4<f32> {
    return vec4<f32>(p / (view.size * 0.5), 0.0, 1.0);
}

// Farben an hellen und dunklen Grund anpassen, gleich wie in der Android-App
fn resolve(c: u32) -> vec4<f32> {
    let dark = view.dark != 0u;
    if (c == 1u) { return select(vec4<f32>(17.0, 19.0, 21.0, 255.0), vec4<f32>(233.0, 237.0, 239.0, 255.0), dark) / 255.0; }
    if (c == 2u) { return select(vec4<f32>(255.0), vec4<f32>(11.0, 14.0, 16.0, 255.0), dark) / 255.0; }
    var v = vec3<f32>(f32((c >> 16u) & 255u), f32((c >> 8u) & 255u), f32(c & 255u));
    let a = f32(c >> 24u) / 255.0;
    // Alpha knapp unter 1: Farbe ist bewusst so gewählt (grauer Grundriss) und bleibt, wie sie ist
    if (a < 1.0) { return vec4<f32>(v / 255.0, 1.0); }
    let l = dot(v, vec3<f32>(0.2126, 0.7152, 0.0722)) / 255.0;
    if (dark && l < 0.22) {
        v = v + (vec3<f32>(235.0, 238.0, 240.0) - v) * ((0.22 - l) / 0.22 * 0.55 + 0.12);
    } else if (!dark && l > 0.72) {
        let spread = max(v.x, max(v.y, v.z)) - min(v.x, min(v.y, v.z));
        v = v * select(0.62, 0.12, l > 0.93 && spread < 24.0);
    }
    return vec4<f32>(v / 255.0, a);
}

const LINE: u32 = 0u;
const TRI: u32 = 1u;
const CROSS_H: u32 = 2u;
const CROSS_V: u32 = 3u;
const BAR: u32 = 4u;
const THIN: u32 = 5u;
const ARC: u32 = 6u;

@vertex
fn shape_vs(
    @builtin(vertex_index) i: u32,
    @location(0) a: vec4<f32>,
    @location(1) b: vec4<f32>,
    @location(2) c: vec4<f32>,
    @location(3) color: u32,
    @location(4) info: u32,
) -> Out {
    let kind = info >> 16u;
    if (!shown(info & 0xffffu)) { return hidden(); }
    var o: Out;
    o.color = resolve(color);
    if (kind == TRI) {
        // Vierte Ecke gleich der dritten: ergibt nur ein Dreieck
        o.pos = clip(px(select(select(c, b, i == 1u), a, i == 0u)));
        return o;
    }
    if (kind == ARC && view.fine_arcs != 0u) { return hidden(); }
    var p = px(a);
    var q = px(b);
    let hair = 1.1 * view.dp;
    var w = hair;
    var row = 0.0;
    if (kind == BAR) {
        let h = c.x * view.k;
        if (h < 1.2 || h >= 3.2) { return hidden(); }
        w = h * 0.6;
        o.color.a = o.color.a * 0.376;
    } else if (kind == THIN) {
        // Dünner als ein Bildpunkt: als zarte Linie zeichnen statt verlieren
        let t = c.x * view.k;
        if (t >= 1.2) { return hidden(); }
        w = 1.0;
        o.color.a = o.color.a * clamp(t, 0.3, 1.0);
    } else {
        if (view.weights != 0u && c.x > 0.27) { w = hair * min(4.5, 0.45 + c.x / 0.45); }
        if (c.y > 0.0) { w = max(w, min(c.y * view.k, 4000.0)); }
        if (kind == CROSS_H) { p.x -= 3.0 * view.dp; q.x += 3.0 * view.dp; }
        if (kind == CROSS_V) { p.y -= 3.0 * view.dp; q.y += 3.0 * view.dp; }
        row = c.w;
    }
    // Auf das Bild zuschneiden, damit sehr lange Strecken genau bleiben
    let m = view.size * 0.5 + vec2<f32>(w + 4.0);
    let d = q - p;
    var t0 = 0.0;
    var t1 = 1.0;
    for (var e = 0; e < 4; e++) {
        let axis = e / 2;
        let s = select(1.0, -1.0, e % 2 == 0);
        let dp = s * d[axis];
        let room = m[axis] - s * p[axis];
        if (abs(dp) < 1e-20) {
            if (room < 0.0) { return hidden(); }
        } else if (dp < 0.0) {
            t0 = max(t0, room / dp);
        } else {
            t1 = min(t1, room / dp);
        }
    }
    if (t0 > t1) { return hidden(); }
    let full = length(d);
    let dir = select(vec2<f32>(1.0, 0.0), d / max(full, 1e-30), full > 1e-6);
    let origin = p + d * t0;
    let len = full * (t1 - t0);
    if (row > 0.0) {
        let total = textureLoad(dashes, vec2<i32>(1, i32(row) - 1), 0).r * view.k;
        if (total < 5.0 * max(1.0, w * 0.8)) { row = 0.0; }
    }
    let hw = w * 0.5;
    let r = hw + 1.0;
    let corner = vec2<f32>(f32(i & 1u), f32(i >> 1u) * 2.0 - 1.0);
    let s = corner.x * len + (corner.x * 2.0 - 1.0) * r;
    let t = corner.y * r;
    o.pos = clip(origin + dir * s + vec2<f32>(-dir.y, dir.x) * t);
    o.st = vec2<f32>(s, t);
    o.shape = vec4<f32>(len, hw, c.z * view.k + full * t0, 1.0);
    o.dash = vec2<f32>(row, view.k);
    return o;
}

fn dash_distance(o: Out) -> f32 {
    let row = i32(o.dash.x) - 1;
    let k = o.dash.y;
    let n = i32(textureLoad(dashes, vec2<i32>(0, row), 0).r);
    let total = textureLoad(dashes, vec2<i32>(1, row), 0).r * k;
    let s = o.st.x;
    // Stelle im Muster; der Strich davor und danach zählt mit, wegen der runden Enden
    let u = o.shape.z + s;
    let at = u - floor(u / total) * total;
    var best = 1e9;
    var e = 0.0;
    for (var j = 0; j < n; j++) {
        let d = textureLoad(dashes, vec2<i32>(j + 2, row), 0).r * k;
        if (d >= 0.0) {
            let l = max(d, 0.5);
            for (var w = -1; w <= 1; w++) {
                let a = max(e + f32(w) * total - at + s, 0.0);
                let b = min(e + l + f32(w) * total - at + s, o.shape.x);
                if (a <= b) { best = min(best, max(max(a - s, s - b), 0.0)); }
            }
        }
        e += abs(d);
    }
    return best;
}

@fragment
fn shape_fs(o: Out) -> @location(0) vec4<f32> {
    if (o.shape.w == 0.0) { return vec4<f32>(o.color.rgb * o.color.a, o.color.a); }
    var along = max(max(-o.st.x, o.st.x - o.shape.x), 0.0);
    if (o.dash.x > 0.0) { along = dash_distance(o); }
    let d = length(vec2<f32>(along, o.st.y));
    let a = o.color.a * clamp(o.shape.y + 0.5 - d, 0.0, 1.0);
    if (a <= 0.0) { discard; }
    return vec4<f32>(o.color.rgb * a, a);
}

@vertex
fn glyph_vs(
    @location(0) p: vec2<f32>,
    @location(1) at: vec4<f32>,
    @location(2) u: vec2<f32>,
    @location(3) v: vec2<f32>,
    @location(4) color: u32,
    @location(5) layer: u32,
) -> Out {
    if (!shown(layer) || length(v) * view.k < 3.2) { return hidden(); }
    var o: Out;
    o.color = resolve(color);
    o.pos = clip(px(at) + (u * p.x + v * p.y) * view.k);
    return o;
}

// Hinterlegtes Seitenbild
@group(1) @binding(0) var image: texture_2d<f32>;
@group(1) @binding(1) var image_sampler: sampler;

struct ImageOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn image_vs(@builtin(vertex_index) i: u32, @location(0) a: vec4<f32>, @location(1) b: vec4<f32>) -> ImageOut {
    let uv = vec2<f32>(f32(i & 1u), f32(i >> 1u));
    let p = px(a);
    let q = px(b);
    var o: ImageOut;
    o.pos = clip(vec2<f32>(mix(p.x, q.x, uv.x), mix(p.y, q.y, uv.y)));
    o.uv = vec2<f32>(uv.x, 1.0 - uv.y);
    return o;
}

@fragment
fn image_fs(o: ImageOut) -> @location(0) vec4<f32> {
    return vec4<f32>(textureSample(image, image_sampler, o.uv).rgb, 1.0);
}
