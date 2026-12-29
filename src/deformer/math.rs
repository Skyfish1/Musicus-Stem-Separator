//! Dense native CPU operators for the local noncommercial DeFormer implementation.
//! Parameters and layer layout derived from Meta's DeFormer. See LICENSE-DeFormer.txt.
#[cfg(target_os = "macos")]
#[link(name = "Accelerate", kind = "framework")]
unsafe extern "C" {
    fn cblas_sgemm(
        layout: i32,
        ta: i32,
        tb: i32,
        m: i32,
        n: i32,
        k: i32,
        alpha: f32,
        a: *const f32,
        lda: i32,
        b: *const f32,
        ldb: i32,
        beta: f32,
        c: *mut f32,
        ldc: i32,
    );
    fn vvexpf(dst: *mut f32, src: *const f32, n: *const i32);
}

/// Row-major C = alpha * A * op(B) + beta * C.
#[inline]
pub(super) fn mat(
    a: &[f32],
    b: &[f32],
    c: &mut [f32],
    k: usize,
    transpose: bool,
    alpha: f32,
    beta: f32,
) {
    let m = a.len() / k;
    let n = b.len() / k;
    assert!(k > 0 && m > 0 && n > 0 && (m | k | n) <= i32::MAX as usize);
    assert_eq!(a.len(), m * k);
    assert_eq!(b.len(), k * n);
    assert_eq!(c.len(), m * n);
    // SAFETY: Input strides are dense. Slice bounds and dimensions are checked above.
    // c exclusively borrows a separate m*n allocation. The call is synchronous.
    #[cfg(target_os = "macos")]
    unsafe {
        cblas_sgemm(
            101,
            111,
            if transpose { 112 } else { 111 },
            m as _,
            n as _,
            k as _,
            alpha,
            a.as_ptr(),
            k as _,
            b.as_ptr(),
            if transpose { k } else { n } as _,
            beta,
            c.as_mut_ptr(),
            n as _,
        );
    }
    #[cfg(not(target_os = "macos"))]
    unsafe {
        let (bs0, bs1) = if transpose {
            (1, k as isize)
        } else {
            (n as isize, 1)
        };
        matrixmultiply::sgemm(
            m,
            k,
            n,
            alpha,
            a.as_ptr(),
            k as isize,
            1,
            b.as_ptr(),
            bs0,
            bs1,
            beta,
            c.as_mut_ptr(),
            n as isize,
            1,
        );
    }
}
#[inline]
pub(super) fn exp(v: &mut [f32]) {
    #[cfg(target_os = "macos")]
    {
        let n = i32::try_from(v.len()).unwrap();
        // SAFETY: vForce supports in-place operations on n contiguous floats.
        unsafe {
            vvexpf(v.as_mut_ptr(), v.as_ptr(), &n);
        }
    }
    #[cfg(not(target_os = "macos"))]
    for x in v {
        *x = x.exp();
    }
}
pub(super) fn gelu(a: &mut [f32]) {
    // erf from Abramowitz/Stegun 7.1.26. Keep the exponential in a single array call.
    let mut buf = [0.; 4096];
    for block in a.chunks_mut(buf.len()) {
        let row = &mut buf[..block.len()];
        for (x, e) in block.iter().zip(row.iter_mut()) {
            *e = -0.5 * x * x;
        }
        exp(row);
        for (x, &e) in block.iter_mut().zip(row.iter()) {
            let t = 1. / (1. + 0.231_641_9 * x.abs());
            let p = t
                * (0.254_829_6
                    + t * (-0.284_496_72
                        + t * (1.421_413_8 + t * (-1.453_152_1 + t * 1.061_405_4))));
            let tail = 0.5 * p * e;
            *x *= if *x < 0. { tail } else { 1. - tail };
        }
    }
}
#[inline]
fn sum_of(a: &[f32], mapper: impl Fn(f32) -> f32) -> f32 {
    let mut lanes = [0f32; 8];
    let mut blocks = a.chunks_exact(8);
    for block in &mut blocks {
        for j in 0..8 {
            lanes[j] += mapper(block[j])
        }
    }
    let mut sum = 0.;
    for v in lanes {
        sum += v
    }
    for &v in blocks.remainder() {
        sum += mapper(v)
    }
    sum
}
#[inline]
pub(super) fn rms_inverse(a: &[f32]) -> f32 {
    (sum_of(a, |x| x * x) / a.len() as f32 + 1e-6)
        .sqrt()
        .recip()
}
#[inline]
fn moments(x: &[f32]) -> (f32, f32) {
    let mean = sum_of(x, |v| v) / x.len() as f32;
    let var = sum_of(x, |v| (v - mean) * (v - mean)) / x.len() as f32;
    (mean, (var + 1e-5).sqrt().recip())
}
pub(super) fn norm(x: &[f32], out: &mut [f32], (w, b): (&[f32], &[f32]), group: usize) {
    let c = w.len();
    assert_eq!(x.len(), out.len());
    assert_eq!(c, b.len());
    assert_eq!(x.len() % (group * c), 0);
    for (a, o) in x
        .chunks_exact(group * c)
        .zip(out.chunks_exact_mut(group * c))
    {
        let (m, r) = moments(a);
        for (src, dst) in a.chunks_exact(c).zip(o.chunks_exact_mut(c)) {
            for j in 0..c {
                dst[j] = (src[j] - m) * r * w[j] + b[j]
            }
        }
    }
}
pub(super) fn add_bias(x: &mut [f32], b: &[f32]) {
    assert_eq!(x.len() % b.len(), 0);
    for row in x.chunks_exact_mut(b.len()) {
        for (s, &bias) in row.iter_mut().zip(b.iter()) {
            *s += bias;
        }
    }
}
pub(super) fn linear(x: &[f32], (w, b): (&[f32], &[f32]), out: &mut [f32], residual: bool) {
    mat(x, w, out, w.len() / b.len(), true, 1., f32::from(residual));
    add_bias(out, b);
}
pub(super) fn softmax(x: &mut [f32], n: usize) {
    for row in x.chunks_exact_mut(n) {
        let mut best = [f32::NEG_INFINITY; 8];
        let mut blocks = row.chunks_exact(8);
        for b in &mut blocks {
            for j in 0..8 {
                if b[j] > best[j] {
                    best[j] = b[j]
                }
            }
        }
        let mut max = best.into_iter().fold(f32::NEG_INFINITY, f32::max);
        for &v in blocks.remainder() {
            max = max.max(v);
        }
        for e in row {
            *e -= max;
        }
    }
    exp(x);
    for row in x.chunks_exact_mut(n) {
        let scale = sum_of(row, |v| v).recip();
        for e in row {
            *e *= scale;
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn matrix_layout() {
        for t in [false, true] {
            let a = [1., 2., 3., 4., 5., 6.];
            let b = if t { [1., 3., 5., 2., 4., 6.] } else { a };
            let mut out = [1.; 4];
            mat(&a, &b, &mut out, 3, t, 1., 1.);
            assert_eq!(out, [23., 29., 50., 65.]);
        }
    }
    #[test]
    fn activation() {
        let mut x = [-5., -2., -1., -0.3, 0., 0.3, 1., 2., 5.];
        gelu(&mut x);
        for (v, e) in x.iter().zip([
            -1.433e-6,
            -0.04550026,
            -0.15865525,
            -0.11462657,
            0.,
            0.18537343,
            0.841_344_8,
            1.9544997,
            4.9999986,
        ]) {
            assert!((*v - e).abs() < 1e-6, "{v} vs {e}");
        }
        let mut f = [1000., 999., 1000.];
        softmax(&mut f, 3);
        assert!((f[0] - 0.4223188).abs() < 1e-6);
    }
}
