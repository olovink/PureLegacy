//! Java 1.12.2 noise generators, ported from `net.minecraft.world.gen`.
//!
//! These are deliberately not interchangeable with the `noise` crate: Minecraft
//! seeds one generator per octave from a `java.util.Random`, so the octave
//! count, permutation table and RNG sequence all affect the terrain.

use super::java_random::JavaRandom;

const GRAD_X: [f64; 16] = [
    1.0, -1.0, 1.0, -1.0, 1.0, -1.0, 1.0, -1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, -1.0, 0.0,
];
const GRAD_Y: [f64; 16] = [
    1.0, 1.0, -1.0, -1.0, 0.0, 0.0, 0.0, 0.0, 1.0, -1.0, 1.0, -1.0, 1.0, -1.0, 1.0, -1.0,
];
const GRAD_Z: [f64; 16] = [
    0.0, 0.0, 0.0, 0.0, 1.0, 1.0, -1.0, -1.0, 1.0, 1.0, -1.0, -1.0, 0.0, 1.0, 0.0, -1.0,
];

#[inline(always)]
fn fade(t: f64) -> f64 {
    t * t * t * (t * (t * 6.0 - 15.0) + 10.0)
}

#[inline(always)]
fn lerp(t: f64, a: f64, b: f64) -> f64 {
    a + t * (b - a)
}

/// Floor with Java's `(int)` conversion behaviour for negative values.
#[inline(always)]
fn int_floor(value: f64) -> i32 {
    let truncated = value as i32;
    if value < truncated as f64 {
        truncated - 1
    } else {
        truncated
    }
}

#[inline]
fn long_floor(value: f64) -> i64 {
    let truncated = value as i64;
    if value < truncated as f64 {
        truncated - 1
    } else {
        truncated
    }
}

#[derive(Clone)]
pub struct NoiseGeneratorImproved {
    permutations: [i32; 512],
    x_coord: f64,
    y_coord: f64,
    z_coord: f64,
}

impl NoiseGeneratorImproved {
    pub fn new(random: &mut JavaRandom) -> Self {
        let mut permutations = [0i32; 512];
        for (i, value) in permutations.iter_mut().enumerate().take(256) {
            *value = i as i32;
        }
        let x_coord = random.next_double() * 256.0;
        let y_coord = random.next_double() * 256.0;
        let z_coord = random.next_double() * 256.0;

        for l in 0..256usize {
            let j = random.next_int_bounded(256 - l as i32) as usize + l;
            permutations.swap(l, j);
            permutations[l + 256] = permutations[l];
        }

        Self {
            permutations,
            x_coord,
            y_coord,
            z_coord,
        }
    }

    #[inline(always)]
    fn p(&self, index: i32) -> i32 {
        self.permutations[(index & 511) as usize]
    }

    #[inline(always)]
    fn grad(&self, hash: i32, x: f64, y: f64, z: f64) -> f64 {
        let i = (hash & 15) as usize;
        GRAD_X[i] * x + GRAD_Y[i] * y + GRAD_Z[i] * z
    }

    #[inline]
    fn grad2(&self, hash: i32, x: f64, z: f64) -> f64 {
        let i = (hash & 15) as usize;
        GRAD_X[i] * x + GRAD_Z[i] * z
    }

    /// Equivalent to `populateNoiseArray` for `ySize == 1`.
    #[allow(clippy::too_many_arguments)]
    pub fn populate_noise_2d(
        &self,
        output: &mut [f64],
        x_offset: f64,
        z_offset: f64,
        x_size: usize,
        z_size: usize,
        x_scale: f64,
        z_scale: f64,
        noise_scale: f64,
    ) {
        let inv_scale = 1.0 / noise_scale;
        let mut index = 0usize;

        for j2 in 0..x_size {
            let mut x = x_offset + self.x_coord + j2 as f64 * x_scale;
            let x_floor = int_floor(x);
            let x_int = x_floor & 255;
            x -= x_floor as f64;
            let u = fade(x);

            for j6 in 0..z_size {
                let mut z = z_offset + self.z_coord + j6 as f64 * z_scale;
                let z_floor = int_floor(z);
                let z_int = z_floor & 255;
                z -= z_floor as f64;
                let v = fade(z);

                let i5 = self.p(x_int);
                let j5 = self.p(i5) + z_int;
                let j = self.p(x_int + 1);
                let k5 = self.p(j) + z_int;

                let d14 = lerp(
                    u,
                    self.grad2(self.p(j5), x, z),
                    self.grad(self.p(k5), x - 1.0, 0.0, z),
                );
                let d15 = lerp(
                    u,
                    self.grad(self.p(j5 + 1), x, 0.0, z - 1.0),
                    self.grad(self.p(k5 + 1), x - 1.0, 0.0, z - 1.0),
                );

                output[index] += lerp(v, d14, d15) * inv_scale;
                index += 1;
            }
        }
    }

    /// Equivalent to `populateNoiseArray` for `ySize > 1`.
    #[allow(clippy::too_many_arguments)]
    pub fn populate_noise_3d(
        &self,
        output: &mut [f64],
        x_offset: f64,
        y_offset: f64,
        z_offset: f64,
        x_size: usize,
        y_size: usize,
        z_size: usize,
        x_scale: f64,
        y_scale: f64,
        z_scale: f64,
        noise_scale: f64,
    ) {
        #[cfg(target_arch = "x86_64")]
        {
            if is_x86_feature_detected!("avx2") && is_x86_feature_detected!("fma") {
                unsafe {
                    self.populate_noise_3d_avx2(
                        output,
                        x_offset,
                        y_offset,
                        z_offset,
                        x_size,
                        y_size,
                        z_size,
                        x_scale,
                        y_scale,
                        z_scale,
                        noise_scale,
                    );
                }
                return;
            }
        }
        self.populate_noise_3d_scalar(
            output,
            x_offset,
            y_offset,
            z_offset,
            x_size,
            y_size,
            z_size,
            x_scale,
            y_scale,
            z_scale,
            noise_scale,
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn populate_noise_3d_scalar(
        &self,
        output: &mut [f64],
        x_offset: f64,
        y_offset: f64,
        z_offset: f64,
        x_size: usize,
        y_size: usize,
        z_size: usize,
        x_scale: f64,
        y_scale: f64,
        z_scale: f64,
        noise_scale: f64,
    ) {
        debug_assert!(output.len() >= x_size * y_size * z_size);
        let inv_scale = 1.0 / noise_scale;
        let mut index = 0usize;
        let mut last_y_int = -1i32;
        let mut d1 = 0.0f64;
        let mut d2 = 0.0f64;
        let mut d3 = 0.0f64;
        let mut d4 = 0.0f64;

        for l2 in 0..x_size {
            let mut x = x_offset + self.x_coord + l2 as f64 * x_scale;
            let x_floor = int_floor(x);
            let x_int = x_floor & 255;
            x -= x_floor as f64;
            let u = fade(x);

            for k3 in 0..z_size {
                let mut z = z_offset + self.z_coord + k3 as f64 * z_scale;
                let z_floor = int_floor(z);
                let z_int = z_floor & 255;
                z -= z_floor as f64;
                let w = fade(z);

                for j4 in 0..y_size {
                    let mut y = y_offset + self.y_coord + j4 as f64 * y_scale;
                    let y_floor = int_floor(y);
                    let y_int = y_floor & 255;
                    y -= y_floor as f64;
                    let t = fade(y);

                    if j4 == 0 || y_int != last_y_int {
                        last_y_int = y_int;
                        let l = self.p(x_int) + y_int;
                        let i1 = self.p(l) + z_int;
                        let j1 = self.p(l + 1) + z_int;
                        let k1 = self.p(x_int + 1) + y_int;
                        let l1 = self.p(k1) + z_int;
                        let i2 = self.p(k1 + 1) + z_int;

                        d1 = lerp(
                            u,
                            self.grad(self.p(i1), x, y, z),
                            self.grad(self.p(l1), x - 1.0, y, z),
                        );
                        d2 = lerp(
                            u,
                            self.grad(self.p(j1), x, y - 1.0, z),
                            self.grad(self.p(i2), x - 1.0, y - 1.0, z),
                        );
                        d3 = lerp(
                            u,
                            self.grad(self.p(i1 + 1), x, y, z - 1.0),
                            self.grad(self.p(l1 + 1), x - 1.0, y, z - 1.0),
                        );
                        d4 = lerp(
                            u,
                            self.grad(self.p(j1 + 1), x, y - 1.0, z - 1.0),
                            self.grad(self.p(i2 + 1), x - 1.0, y - 1.0, z - 1.0),
                        );
                    }

                    let d11 = lerp(t, d1, d2);
                    let d12 = lerp(t, d3, d4);
                    unsafe {
                        *output.get_unchecked_mut(index) += lerp(w, d11, d12) * inv_scale;
                    }
                    index += 1;
                }
            }
        }
    }

    #[cfg(target_arch = "x86_64")]
    #[target_feature(enable = "avx2,fma")]
    #[allow(clippy::too_many_arguments)]
    unsafe fn populate_noise_3d_avx2(
        &self,
        output: &mut [f64],
        x_offset: f64,
        y_offset: f64,
        z_offset: f64,
        x_size: usize,
        y_size: usize,
        z_size: usize,
        x_scale: f64,
        y_scale: f64,
        z_scale: f64,
        noise_scale: f64,
    ) {
        use core::arch::x86_64::*;
        debug_assert!(output.len() >= x_size * y_size * z_size);
        let inv_scale = 1.0 / noise_scale;
        let inv_scale_v = _mm256_set1_pd(inv_scale);
        let mut index = 0usize;

        for l2 in 0..x_size {
            let mut x = x_offset + self.x_coord + l2 as f64 * x_scale;
            let x_floor = int_floor(x);
            let x_int = x_floor & 255;
            x -= x_floor as f64;
            let u = fade(x);

            for k3 in 0..z_size {
                let mut z = z_offset + self.z_coord + k3 as f64 * z_scale;
                let z_floor = int_floor(z);
                let z_int = z_floor & 255;
                z -= z_floor as f64;
                let w = fade(z);
                let w_v = _mm256_set1_pd(w);

                let mut last_y_int = -1i32;
                let mut d1 = 0.0f64;
                let mut d2 = 0.0f64;
                let mut d3 = 0.0f64;
                let mut d4 = 0.0f64;

                let mut j4 = 0usize;
                while j4 + 4 <= y_size {
                    let mut t_arr = [0.0f64; 4];
                    let mut d1a = [0.0f64; 4];
                    let mut d2a = [0.0f64; 4];
                    let mut d3a = [0.0f64; 4];
                    let mut d4a = [0.0f64; 4];
                    for k in 0..4 {
                        let mut y = y_offset + self.y_coord + (j4 + k) as f64 * y_scale;
                        let yf = int_floor(y);
                        let yi = yf & 255;
                        y -= yf as f64;
                        t_arr[k] = fade(y);
                        if j4 + k == 0 || yi != last_y_int {
                            last_y_int = yi;
                            let l = self.p(x_int) + yi;
                            let i1 = self.p(l) + z_int;
                            let j1 = self.p(l + 1) + z_int;
                            let k1 = self.p(x_int + 1) + yi;
                            let l1 = self.p(k1) + z_int;
                            let i2 = self.p(k1 + 1) + z_int;
                            d1 = lerp(
                                u,
                                self.grad(self.p(i1), x, y, z),
                                self.grad(self.p(l1), x - 1.0, y, z),
                            );
                            d2 = lerp(
                                u,
                                self.grad(self.p(j1), x, y - 1.0, z),
                                self.grad(self.p(i2), x - 1.0, y - 1.0, z),
                            );
                            d3 = lerp(
                                u,
                                self.grad(self.p(i1 + 1), x, y, z - 1.0),
                                self.grad(self.p(l1 + 1), x - 1.0, y, z - 1.0),
                            );
                            d4 = lerp(
                                u,
                                self.grad(self.p(j1 + 1), x, y - 1.0, z - 1.0),
                                self.grad(self.p(i2 + 1), x - 1.0, y - 1.0, z - 1.0),
                            );
                        }
                        d1a[k] = d1;
                        d2a[k] = d2;
                        d3a[k] = d3;
                        d4a[k] = d4;
                    }

                    let t_v = _mm256_loadu_pd(t_arr.as_ptr());
                    let d1v = _mm256_loadu_pd(d1a.as_ptr());
                    let d2v = _mm256_loadu_pd(d2a.as_ptr());
                    let d3v = _mm256_loadu_pd(d3a.as_ptr());
                    let d4v = _mm256_loadu_pd(d4a.as_ptr());
                    let d11 = _mm256_fmadd_pd(t_v, _mm256_sub_pd(d2v, d1v), d1v);
                    let d12 = _mm256_fmadd_pd(t_v, _mm256_sub_pd(d4v, d3v), d3v);
                    let res = _mm256_fmadd_pd(w_v, _mm256_sub_pd(d12, d11), d11);
                    let scaled = _mm256_mul_pd(res, inv_scale_v);
                    let mut tmp = [0.0f64; 4];
                    _mm256_storeu_pd(tmp.as_mut_ptr(), scaled);
                    for (k, &value) in tmp.iter().enumerate() {
                        *output.get_unchecked_mut(index + k) += value;
                    }
                    index += 4;
                    j4 += 4;
                }

                while j4 < y_size {
                    let mut y = y_offset + self.y_coord + j4 as f64 * y_scale;
                    let yf = int_floor(y);
                    let yi = yf & 255;
                    y -= yf as f64;
                    let t = fade(y);
                    if j4 == 0 || yi != last_y_int {
                        last_y_int = yi;
                        let l = self.p(x_int) + yi;
                        let i1 = self.p(l) + z_int;
                        let j1 = self.p(l + 1) + z_int;
                        let k1 = self.p(x_int + 1) + yi;
                        let l1 = self.p(k1) + z_int;
                        let i2 = self.p(k1 + 1) + z_int;
                        d1 = lerp(
                            u,
                            self.grad(self.p(i1), x, y, z),
                            self.grad(self.p(l1), x - 1.0, y, z),
                        );
                        d2 = lerp(
                            u,
                            self.grad(self.p(j1), x, y - 1.0, z),
                            self.grad(self.p(i2), x - 1.0, y - 1.0, z),
                        );
                        d3 = lerp(
                            u,
                            self.grad(self.p(i1 + 1), x, y, z - 1.0),
                            self.grad(self.p(l1 + 1), x - 1.0, y, z - 1.0),
                        );
                        d4 = lerp(
                            u,
                            self.grad(self.p(j1 + 1), x, y - 1.0, z - 1.0),
                            self.grad(self.p(i2 + 1), x - 1.0, y - 1.0, z - 1.0),
                        );
                    }
                    let d11 = lerp(t, d1, d2);
                    let d12 = lerp(t, d3, d4);
                    *output.get_unchecked_mut(index) += lerp(w, d11, d12) * inv_scale;
                    index += 1;
                    j4 += 1;
                }
            }
        }
    }
}

#[derive(Clone)]
pub struct NoiseGeneratorOctaves {
    generators: Vec<NoiseGeneratorImproved>,
}

impl NoiseGeneratorOctaves {
    pub fn new(random: &mut JavaRandom, octaves: usize) -> Self {
        let generators = (0..octaves)
            .map(|_| NoiseGeneratorImproved::new(random))
            .collect();
        Self { generators }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn generate(
        &self,
        output: &mut [f64],
        x_offset: i32,
        y_offset: i32,
        z_offset: i32,
        x_size: usize,
        y_size: usize,
        z_size: usize,
        x_scale: f64,
        y_scale: f64,
        z_scale: f64,
    ) {
        output[..x_size * y_size * z_size].fill(0.0);
        let mut amplitude = 1.0f64;

        for generator in &self.generators {
            let mut x = x_offset as f64 * amplitude * x_scale;
            let y = y_offset as f64 * amplitude * y_scale;
            let mut z = z_offset as f64 * amplitude * z_scale;

            let mut x_floor = long_floor(x);
            let mut z_floor = long_floor(z);
            x -= x_floor as f64;
            z -= z_floor as f64;
            x_floor %= 16_777_216;
            z_floor %= 16_777_216;
            x += x_floor as f64;
            z += z_floor as f64;

            if y_size == 1 {
                generator.populate_noise_2d(
                    output,
                    x,
                    z,
                    x_size,
                    z_size,
                    x_scale * amplitude,
                    z_scale * amplitude,
                    amplitude,
                );
            } else {
                generator.populate_noise_3d(
                    output,
                    x,
                    y,
                    z,
                    x_size,
                    y_size,
                    z_size,
                    x_scale * amplitude,
                    y_scale * amplitude,
                    z_scale * amplitude,
                    amplitude,
                );
            }
            amplitude *= 0.5;
        }
    }

    pub fn generate_2d(
        &self,
        output: &mut [f64],
        offset: (i32, i32),
        size: (usize, usize),
        scale: (f64, f64),
    ) {
        let (x_offset, z_offset) = offset;
        let (x_size, z_size) = size;
        let (x_scale, z_scale) = scale;
        self.generate(
            output, x_offset, 10, z_offset, x_size, 1, z_size, x_scale, 1.0, z_scale,
        );
    }

    #[allow(clippy::too_many_arguments)]
    pub fn generate_pair(
        &self,
        other: &Self,
        out_a: &mut [f64],
        out_b: &mut [f64],
        x_offset: i32,
        y_offset: i32,
        z_offset: i32,
        x_size: usize,
        y_size: usize,
        z_size: usize,
        x_scale: f64,
        y_scale: f64,
        z_scale: f64,
    ) {
        let len = x_size * y_size * z_size;
        out_a[..len].fill(0.0);
        out_b[..len].fill(0.0);
        let mut amplitude = 1.0f64;
        let octaves = self.generators.len().min(other.generators.len());
        for i in 0..octaves {
            let g_a = &self.generators[i];
            let g_b = &other.generators[i];
            let mut x = x_offset as f64 * amplitude * x_scale;
            let y = y_offset as f64 * amplitude * y_scale;
            let mut z = z_offset as f64 * amplitude * z_scale;

            let mut x_floor = long_floor(x);
            let mut z_floor = long_floor(z);
            x -= x_floor as f64;
            z -= z_floor as f64;
            x_floor %= 16_777_216;
            z_floor %= 16_777_216;
            x += x_floor as f64;
            z += z_floor as f64;

            let xs = x_scale * amplitude;
            let ys = y_scale * amplitude;
            let zs = z_scale * amplitude;
            if y_size == 1 {
                g_a.populate_noise_2d(out_a, x, z, x_size, z_size, xs, zs, amplitude);
                g_b.populate_noise_2d(out_b, x, z, x_size, z_size, xs, zs, amplitude);
            } else {
                g_a.populate_noise_3d(
                    out_a, x, y, z, x_size, y_size, z_size, xs, ys, zs, amplitude,
                );
                g_b.populate_noise_3d(
                    out_b, x, y, z, x_size, y_size, z_size, xs, ys, zs, amplitude,
                );
            }
            amplitude *= 0.5;
        }
    }
}

const SIMPLEX_GRAD3: [[i32; 3]; 12] = [
    [1, 1, 0],
    [-1, 1, 0],
    [1, -1, 0],
    [-1, -1, 0],
    [1, 0, 1],
    [-1, 0, 1],
    [1, 0, -1],
    [-1, 0, -1],
    [0, 1, 1],
    [0, -1, 1],
    [0, 1, -1],
    [0, -1, -1],
];
const SQRT_3: f64 = 1.7320508075688772;
const F2: f64 = 0.5 * (SQRT_3 - 1.0);
const G2: f64 = (3.0 - SQRT_3) / 6.0;

#[derive(Clone)]
pub struct NoiseGeneratorSimplex {
    p: [i32; 512],
    xo: f64,
    yo: f64,
}

impl NoiseGeneratorSimplex {
    pub fn new(random: &mut JavaRandom) -> Self {
        let mut p = [0i32; 512];
        for (i, value) in p.iter_mut().enumerate().take(256) {
            *value = i as i32;
        }
        let xo = random.next_double() * 256.0;
        let yo = random.next_double() * 256.0;
        let _zo = random.next_double() * 256.0;

        for l in 0..256usize {
            let j = random.next_int_bounded(256 - l as i32) as usize + l;
            p.swap(l, j);
            p[l + 256] = p[l];
        }

        Self { p, xo, yo }
    }

    #[inline]
    fn pi(&self, index: i32) -> i32 {
        self.p[(index & 511) as usize]
    }

    #[inline]
    fn dot(grad: i32, x: f64, y: f64) -> f64 {
        let index = (grad % 12) as usize;
        SIMPLEX_GRAD3[index][0] as f64 * x + SIMPLEX_GRAD3[index][1] as f64 * y
    }

    /// Exact `NoiseGeneratorSimplex.getValue` for temperature sampling.
    pub fn get_value(&self, x: f64, z: f64) -> f64 {
        let s = (x + z) * F2;
        let i = Self::fast_floor(x + s);
        let j = Self::fast_floor(z + s);
        let t = (i + j) as f64 * G2;
        let x0 = i as f64 - t;
        let y0 = j as f64 - t;
        let x1 = x - x0;
        let y1 = z - y0;

        let (i1, j1) = if x1 > y1 { (1, 0) } else { (0, 1) };

        let x2 = x1 - i1 as f64 + G2;
        let y2 = y1 - j1 as f64 + G2;
        let x3 = x1 - 1.0 + 2.0 * G2;
        let y3 = y1 - 1.0 + 2.0 * G2;

        let ii = i & 255;
        let jj = j & 255;
        let g0 = self.pi(ii + self.pi(jj)) % 12;
        let g1 = self.pi(ii + i1 + self.pi(jj + j1)) % 12;
        let g2 = self.pi(ii + 1 + self.pi(jj + 1)) % 12;

        let mut contributions = 0.0f64;
        for (grad, dx, dy) in [(g0, x1, y1), (g1, x2, y2), (g2, x3, y3)] {
            let t = 0.5 - dx * dx - dy * dy;
            if t >= 0.0 {
                let t = t * t;
                contributions += t * t * Self::dot(grad, dx, dy);
            }
        }
        70.0 * contributions
    }

    #[inline]
    fn fast_floor(value: f64) -> i32 {
        if value > 0.0 {
            value as i32
        } else {
            (value as i32) - 1
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn add(
        &self,
        output: &mut [f64],
        x_offset: f64,
        z_offset: f64,
        x_size: usize,
        z_size: usize,
        x_scale: f64,
        z_scale: f64,
        amplitude: f64,
    ) {
        let mut index = 0usize;

        for j in 0..z_size {
            let y = (z_offset + j as f64) * z_scale + self.yo;

            for k in 0..x_size {
                let x = (x_offset + k as f64) * x_scale + self.xo;
                let s = (x + y) * F2;
                let i = Self::fast_floor(x + s);
                let j0 = Self::fast_floor(y + s);
                let t = (i + j0) as f64 * G2;
                let x0 = i as f64 - t;
                let y0 = j0 as f64 - t;
                let x1 = x - x0;
                let y1 = y - y0;

                let (i1, j1) = if x1 > y1 { (1, 0) } else { (0, 1) };

                let x2 = x1 - i1 as f64 + G2;
                let y2 = y1 - j1 as f64 + G2;
                let x3 = x1 - 1.0 + 2.0 * G2;
                let y3 = y1 - 1.0 + 2.0 * G2;

                let ii = i & 255;
                let jj = j0 & 255;
                let g0 = self.pi(ii + self.pi(jj)) % 12;
                let g1 = self.pi(ii + i1 + self.pi(jj + j1)) % 12;
                let g2 = self.pi(ii + 1 + self.pi(jj + 1)) % 12;

                let t0 = 0.5 - x1 * x1 - y1 * y1;
                let n0 = if t0 < 0.0 {
                    0.0
                } else {
                    let t0 = t0 * t0;
                    t0 * t0 * Self::dot(g0, x1, y1)
                };

                let t1 = 0.5 - x2 * x2 - y2 * y2;
                let n1 = if t1 < 0.0 {
                    0.0
                } else {
                    let t1 = t1 * t1;
                    t1 * t1 * Self::dot(g1, x2, y2)
                };

                let t2 = 0.5 - x3 * x3 - y3 * y3;
                let n2 = if t2 < 0.0 {
                    0.0
                } else {
                    let t2 = t2 * t2;
                    t2 * t2 * Self::dot(g2, x3, y3)
                };

                output[index] += 70.0 * (n0 + n1 + n2) * amplitude;
                index += 1;
            }
        }
    }
}

#[derive(Clone)]
pub struct NoiseGeneratorPerlin {
    levels: Vec<NoiseGeneratorSimplex>,
}

impl NoiseGeneratorPerlin {
    pub fn new(random: &mut JavaRandom, levels: usize) -> Self {
        Self {
            levels: (0..levels)
                .map(|_| NoiseGeneratorSimplex::new(random))
                .collect(),
        }
    }

    pub fn get_region(
        &self,
        output: &mut [f64],
        pos: (f64, f64),
        size: (usize, usize),
        scale: (f64, f64),
        continuity: f64,
    ) {
        let (x, z) = pos;
        let (x_size, z_size) = size;
        let (x_scale, z_scale) = scale;
        output[..x_size * z_size].fill(0.0);
        let mut amplitude = 1.0f64;
        let mut frequency = 1.0f64;

        for level in &self.levels {
            level.add(
                output,
                x,
                z,
                x_size,
                z_size,
                x_scale * amplitude * frequency,
                z_scale * amplitude * frequency,
                0.55 / frequency,
            );
            amplitude *= continuity;
            frequency *= 0.5;
        }
    }

    /// Exact `NoiseGeneratorPerlin.getValue` (single octave at unit frequency).
    pub fn get_value(&self, x: f64, z: f64) -> f64 {
        let mut value = 0.0f64;
        let mut frequency = 1.0f64;
        for level in &self.levels {
            value += level.get_value(x * frequency, z * frequency) / frequency;
            frequency *= 0.5;
        }
        value
    }
}
