// Water from above and in first person, out of one picture of the map: how
// far the shore is, how much waves rise there and which way a river runs.

struct Water {
    // Tiles to the shore, below 0 on land.
    off: f32,
    swell: f32,
    run: vec2<f32>,
}

const REACH: f32 = 7.0;
// Seconds between waves at the shore, and tiles between them.
const BEAT: f32 = 7.0;
const APART: f32 = 2.6;

fn water_at(picture: texture_2d<f32>, smoothly: sampler, at: vec2<f32>) -> Water {
    let size = vec2<f32>(textureDimensions(picture)) / 2.0;
    let v = textureSampleLevel(picture, smoothly, at / size, 0.0);
    var out: Water;
    out.off = v.r * (REACH + 1.0) - 1.0;
    out.swell = v.g;
    let run = v.ba * 2.0 - 1.0;
    out.run = select(run, vec2(0.0), length(run) < 0.03);
    return out;
}

fn roll(cell: vec2<i32>) -> f32 {
    var h = (bitcast<u32>(cell.x) * 0x9e3779b1u) ^ (bitcast<u32>(cell.y) * 0x85ebca77u);
    h = (h ^ (h >> 15u)) * 0xc2b2ae3du;
    h = h ^ (h >> 13u);
    return f32(h & 0xffffu) / 65535.0;
}

// Smooth hills, 0 to 1, a hill about one long, out of a picture of `roll`.
fn hills(noise: texture_2d<f32>, around: sampler, p: vec2<f32>) -> f32 {
    let cell = floor(p);
    let f = p - cell;
    let at = cell + f * f * (3.0 - 2.0 * f) + 0.5;
    return textureSampleLevel(noise, around, at / 256.0, 0.0).r;
}

// Short strokes of light on moving water, 0 to 1.
fn strokes(noise: texture_2d<f32>, around: sampler, at: vec2<f32>, secs: f32) -> f32 {
    let p = vec2(at.x * 0.93 + at.y * 0.36, at.y * 0.93 - at.x * 0.36);
    let q = vec2(at.x * 0.97 - at.y * 0.24, at.y * 0.97 + at.x * 0.24);
    let a = hills(noise, around, p * vec2(0.9, 4.6) + vec2(secs * 0.10, secs * 0.16));
    if a < 0.42 {
        return 0.0;
    }
    let b = hills(noise, around, q * vec2(1.5, 5.9) + vec2(31.0 - secs * 0.13, 7.0 - secs * 0.11));
    if a * b < 0.42 {
        return 0.0;
    }
    // Here many, there few.
    let few = hills(noise, around, at * 0.23 + secs * 0.01);
    return smoothstep(0.0, 0.16, a * b - 0.42 - 0.22 * few);
}

// The waves coming in: a crest wherever this is a whole number.
fn coming(noise: texture_2d<f32>, around: sampler, at: vec2<f32>, off: f32, secs: f32) -> f32 {
    return off / APART + secs / BEAT + 1.7 * hills(noise, around, at * 0.13) + 0.35 * hills(noise, around, at * 0.5);
}

// How high the wave at `phase` stands, 0 to 1: steep where it rolls in,
// long behind.
fn crest(phase: f32) -> f32 {
    let f = fract(phase);
    return max(exp(-5.0 * f), smoothstep(0.86, 1.0, f));
}

// How far waves lift open water, in tiles: nothing at the shore, so that it
// meets the ground. Kept in step by `lift` in fps/waves.rs.
fn lift(noise: texture_2d<f32>, around: sampler, at: vec2<f32>, w: Water, secs: f32) -> f32 {
    let off = smoothstep(0.5, 2.0, w.off);
    let near = 1.0 - 0.6 * smoothstep(2.5, 6.0, w.off);
    return 0.17 * w.swell * off * near * crest(coming(noise, around, at, w.off, secs));
}

// Which way the surface leans from small ripples, and how far.
fn slopes(at: vec2<f32>, secs: f32) -> vec2<f32> {
    return lean(at * 1.7 + vec2(secs * 0.25, secs * 0.13))
        + lean(at * 3.1 + vec2(17.0 - secs * 0.3, 5.0 + secs * 0.22)) * 0.7;
}

// The slope of `hills`.
fn lean(p: vec2<f32>) -> vec2<f32> {
    let cell = floor(p);
    let f = p - cell;
    let s = f * f * (3.0 - 2.0 * f);
    let d = 6.0 * f * (1.0 - f);
    let i = vec2<i32>(cell);
    let a = roll(i);
    let b = roll(i + vec2(1, 0));
    let c = roll(i + vec2(0, 1));
    let e = roll(i + vec2(1, 1));
    return d * vec2(mix(b - a, e - c, s.y), mix(c - a, e - b, s.x));
}

// How far the water's edge has run up the shore, in tiles.
fn edge(noise: texture_2d<f32>, around: sampler, at: vec2<f32>, secs: f32) -> f32 {
    let f = fract(coming(noise, around, at, 0.0, secs));
    let out = smoothstep(0.0, 0.16, f) * (1.0 - smoothstep(0.16, 0.95, f));
    return 0.75 - 0.6 * out;
}

// Foam, 0 to 1: the breaking crests, and lace left at the edge.
fn foam(noise: texture_2d<f32>, around: sampler, at: vec2<f32>, w: Water, secs: f32) -> f32 {
    if w.off > 2.9 {
        return 0.0;
    }
    let phase = coming(noise, around, at, w.off, secs);
    let lace = hills(noise, around, at * 3.1 + vec2(secs * 0.05, 0.0)) * 0.6 + hills(noise, around, at * 7.3) * 0.4;
    let breaks = crest(phase) * (1.0 - smoothstep(0.9, 2.9, w.off));
    let run = edge(noise, around, at, secs);
    let line = 1.0 - smoothstep(0.02, 0.09 + 0.2 * lace, abs(w.off - run));
    let wash = 0.45 * smoothstep(0.0, 0.3, run - w.off);
    return smoothstep(0.5, 0.75, breaks * 0.8 + lace * 0.4)
        * smoothstep(0.34, 0.5, lace + breaks * 0.25) * 0.85
        + max(line * (0.35 + 0.55 * smoothstep(0.35, 0.6, lace)), wash * smoothstep(0.42, 0.56, lace));
}

// Streaks drawn out along the way the water runs, and carried down it.
fn streaks(noise: texture_2d<f32>, around: sampler, at: vec2<f32>, run: vec2<f32>, secs: f32) -> f32 {
    var sum = 0.0;
    for (var k = 0; k < 2; k++) {
        let phase = fract(secs * 0.22 + f32(k) * 0.5);
        let start = at - run * (phase - 0.5) * 4.0 + f32(k) * 37.5;
        var line = 0.0;
        for (var n = -2; n <= 2; n++) {
            line += hills(noise, around, (start + run * f32(n) * 0.3) * 3.4);
        }
        sum += line / 5.0 * (1.0 - abs(phase * 2.0 - 1.0));
    }
    return sum;
}

const SHALLOW: vec3<f32> = vec3(0.290, 0.560, 0.600);
const MIDDLE: vec3<f32> = vec3(0.205, 0.420, 0.640);
const DEEP: vec3<f32> = vec3(0.125, 0.275, 0.500);
const LIGHT: vec3<f32> = vec3(0.700, 0.850, 0.930);
const WHITE: vec3<f32> = vec3(0.900, 0.950, 0.960);
// Water in a place dug or flooded, as `STILL` has it in baked.rs.
const STILL: vec3<f32> = vec3(0.235, 0.431, 0.667);

// Water from above, in the colours of the baked art (sRGB). `wide` is how
// many tiles a pixel of the screen takes.
fn from_above(noise: texture_2d<f32>, around: sampler, place: vec2<f32>, w: Water, wide: f32, secs: f32) -> vec3<f32> {
    // The art has 32 pixels a tile.
    let at = select(place, (floor(place * 32.0) + 0.5) / 32.0, wide < 0.045);
    let fine = 1.0 - smoothstep(0.04, 0.22, wide);
    if w.off < -0.1 {
        // Hardly stirred; only a share of this shows.
        let a = hills(noise, around, at * 0.8 + vec2(secs * 0.05, secs * 0.03));
        return STILL + vec3(1.3, 1.5, 1.5) * (strokes(noise, around, at, secs * 0.35) * 0.6 + (a - 0.5) * 0.3) * fine;
    }
    var ripple = 0.0;
    if fine > 0.0 {
        ripple = strokes(noise, around, at, secs) * fine;
    }
    let down = smoothstep(0.0, REACH, w.off);
    var c = mix(SHALLOW, MIDDLE, smoothstep(0.0, 0.3, down));
    c = mix(c, DEEP, smoothstep(0.25, 1.0, down));
    let slow = hills(noise, around, at * 0.21 + secs * 0.012) * 0.6 + hills(noise, around, at * 0.57 - secs * 0.02) * 0.4;
    c *= 0.9 + 0.2 * slow;

    let speed = length(w.run);
    if speed > 0.05 && fine > 0.0 {
        let s = streaks(noise, around, at, w.run, secs);
        c = mix(c, LIGHT, smoothstep(0.55, 0.64, s) * 0.34 * fine * speed);
        c *= 1.0 - 0.16 * smoothstep(0.5, 0.3, s) * fine * speed;
    }
    c = mix(c, LIGHT, ripple * 0.3 * (1.0 - 0.8 * speed));
    if w.swell > 0.05 {
        let sea = smoothstep(0.3, 0.9, w.swell);
        let bend = 2.4 * hills(noise, around, at * 0.17) + 0.7 * hills(noise, around, at * 0.6 + secs * 0.05);
        let long = sin(dot(at, vec2(0.62, 0.37)) - secs * 0.55 + bend * 2.0);
        let cross = sin(dot(at, vec2(-0.45, 0.83)) * 1.3 - secs * 0.7 + bend * 1.4);
        let rise = long * 0.6 + cross * 0.4;
        c *= 1.0 + 0.07 * rise * (0.35 + 0.65 * sea);
        c = mix(c, LIGHT, ripple * smoothstep(0.1, 0.7, rise) * 0.4 * sea);
        let near = 1.0 - smoothstep(3.5, 6.0, w.off);
        if near > 0.0 {
            c *= 1.0 + 0.16 * sea * near * (crest(coming(noise, around, at, w.off, secs)) - 0.3);
            let white = clamp(foam(noise, around, at, w, secs), 0.0, 1.0);
            // In steps, as the rest of the art is.
            c = mix(c, WHITE, mix(white, floor(white * 4.0 + 0.5) / 4.0, fine) * sea * 0.85);
        }
    }
    if w.off > 0.3 {
        return c;
    }
    // A thin pale line where still water laps.
    let lap = 0.14 + 0.05 * sin(secs * 0.8 + 6.0 * hills(noise, around, at * 0.4));
    let rim = 1.0 - smoothstep(0.02, 0.09, abs(w.off - lap));
    return mix(c, LIGHT, rim * 0.35 * fine * (1.0 - smoothstep(0.3, 0.9, w.swell)));
}
