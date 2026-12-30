//! What a picture looks like in 64 bytes: enough to sort by colour, to find pictures
//! that resemble one another and to spot copies saved at another size or quality.

use image::DynamicImage;

#[derive(Clone, Debug, PartialEq)]
pub struct Sig {
    /// whether brightness rises from one cell to the next, across and down
    shape: u128,
    /// average colour of each cell of a 4x4 grid
    grid: [[u8; 3]; 16],
}

impl Sig {
    pub fn of(img: &DynamicImage) -> Sig {
        let rgb = img.to_rgb8();
        // averages over an n x n grid
        let cells = |n: usize| {
            let mut sum = vec![[0u32; 4]; n * n];
            for (x, y, p) in rgb.enumerate_pixels() {
                let s = &mut sum[y as usize * n / rgb.height() as usize * n + x as usize * n / rgb.width() as usize];
                for k in 0..3 {
                    s[k] += p[k] as u32;
                }
                s[3] += 1;
            }
            sum
        };
        let light: Vec<i32> = cells(9).iter().map(|s| ((s[0] * 3 + s[1] * 6 + s[2]) / (s[3].max(1) * 10)) as i32).collect();
        let mut shape = 0u128;
        for y in 0..8 {
            for x in 0..8 {
                let here = light[y * 9 + x];
                // a margin, so that noise in flat areas does not count as shape
                shape = shape << 2 | ((light[y * 9 + x + 1] > here + 2) as u128) << 1 | (light[y * 9 + 9 + x] > here + 2) as u128;
            }
        }
        let mut grid = [[0; 3]; 16];
        for (g, s) in grid.iter_mut().zip(cells(4)) {
            *g = [0, 1, 2].map(|k| (s[k] / s[3].max(1)) as u8);
        }
        Sig { shape, grid }
    }

    fn color_gap(&self, o: &Sig) -> f32 {
        let sum: u32 = self.grid.iter().flatten().zip(o.grid.iter().flatten()).map(|(a, b)| a.abs_diff(*b) as u32).sum();
        sum as f32 / (48.0 * 255.0)
    }

    /// 0 = same, about 1 = nothing in common.
    pub fn distance(&self, o: &Sig) -> f32 {
        (self.shape ^ o.shape).count_ones() as f32 / 128.0 + self.color_gap(o) * 1.5
    }

    fn is_copy(&self, o: &Sig) -> bool {
        (self.shape ^ o.shape).count_ones() <= 5 && self.color_gap(o) < 0.02
    }

    /// Sort key: hue in 24 steps, then dark to light; greys last.
    pub fn rainbow(&self) -> (u32, u32) {
        let mut mean = [0f32; 3];
        for c in &self.grid {
            for k in 0..3 {
                mean[k] += c[k] as f32 / 16.0;
            }
        }
        let c = eframe::egui::ecolor::Hsva::from_rgb(mean.map(|v| v / 255.0));
        let light = (c.v * 1000.0) as u32;
        if c.s < 0.13 || c.v < 0.07 { (24, light) } else { ((c.h * 24.0) as u32 % 24, light) }
    }
}

/// Groups of pictures that are copies of one another, biggest group first.
/// `shape` is height / width; crops are not copies.
pub fn copies(sigs: &[Option<Sig>], shape: &[f32]) -> Vec<Vec<usize>> {
    // comparing neighbours in order of shape keeps this from being all against all
    let mut order: Vec<usize> = (0..sigs.len()).filter(|&i| sigs[i].is_some()).collect();
    order.sort_by(|&a, &b| shape[a].total_cmp(&shape[b]));
    let mut root: Vec<usize> = (0..sigs.len()).collect();
    fn find(root: &mut [usize], mut i: usize) -> usize {
        while root[i] != i {
            root[i] = root[root[i]];
            i = root[i];
        }
        i
    }
    for (k, &a) in order.iter().enumerate() {
        let sa = sigs[a].as_ref().unwrap();
        for &b in order[k + 1..].iter().take_while(|&&b| shape[b] <= shape[a] * 1.02) {
            if sa.is_copy(sigs[b].as_ref().unwrap()) {
                let (x, y) = (find(&mut root, a), find(&mut root, b));
                root[x.max(y)] = x.min(y);
            }
        }
    }
    let mut groups = std::collections::BTreeMap::<usize, Vec<usize>>::new();
    for i in 0..sigs.len() {
        let r = find(&mut root, i);
        groups.entry(r).or_default().push(i);
    }
    let mut out: Vec<_> = groups.into_values().filter(|g| g.len() > 1).collect();
    out.sort_by_key(|g| std::cmp::Reverse(g.len()));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{RgbImage, imageops::FilterType};

    /// A few soft blobs, different for every seed.
    fn picture(seed: u32, w: u32, h: u32) -> DynamicImage {
        let r = |k: u32| (crate::media::stable_hash(&format!("{seed}/{k}")) % 1000) as f32 / 1000.0;
        RgbImage::from_fn(w, h, |x, y| {
            let (u, v) = (x as f32 / w as f32, y as f32 / h as f32);
            image::Rgb([0, 1, 2].map(|c| {
                let sum: f32 = (0..4).map(|b| r(b * 9 + c) * (-((u - r(b * 9 + 4)).powi(2) + (v - r(b * 9 + 5)).powi(2)) * 14.0).exp()).sum();
                (sum * 200.0).min(255.0) as u8
            }))
        })
        .into()
    }

    #[test]
    fn copies_are_found_across_size_and_quality() {
        let mut list: Vec<DynamicImage> = (0..60).map(|s| picture(s, 300, 200)).collect();
        // item 60: number 7 at half size; item 61: number 7 as a poor JPEG
        list.push(list[7].resize_exact(150, 100, FilterType::Triangle));
        let mut jpg = Vec::new();
        list[7].to_rgb8().write_with_encoder(image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpg, 35)).unwrap();
        list.push(image::load_from_memory(&jpg).unwrap());
        let small = |i: &DynamicImage| crate::media::shrink(i, 64).unwrap();
        let sigs: Vec<_> = list.iter().map(|i| Some(Sig::of(&small(i)))).collect();
        assert_eq!(copies(&sigs, &vec![0.667; 62]), [vec![7, 60, 61]]);

        let near = (0..60).filter(|&i| i != 7).map(|i| sigs[7].as_ref().unwrap().distance(sigs[i].as_ref().unwrap())).fold(f32::MAX, f32::min);
        assert!(sigs[7].as_ref().unwrap().distance(sigs[61].as_ref().unwrap()) < near);
    }

    #[test]
    fn rainbow_order() {
        let flat = |c: [u8; 3]| Sig::of(&RgbImage::from_pixel(64, 64, image::Rgb(c)).into()).rainbow();
        assert!(flat([200, 20, 20]) < flat([20, 200, 20]) && flat([20, 200, 20]) < flat([20, 20, 200]));
        assert!(flat([20, 20, 200]) < flat([128, 128, 128]));
    }
}
