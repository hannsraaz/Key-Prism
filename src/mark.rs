// Three refracted rays on a rounded graphite tile, shared by shell and window.
pub fn pixels(size: usize) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(size * size * 4);
    for y in 0..size {
        for x in 0..size {
            let mut rgba = [0u32; 4];
            for i in 0..16 {
                let u = (x as f32 + (i % 4) as f32 * 0.25 + 0.125) / size as f32;
                let v = (y as f32 + (i / 4) as f32 * 0.25 + 0.125) / size as f32;
                if ((u - 0.5).abs() - 0.26)
                    .max(0.)
                    .hypot(((v - 0.5).abs() - 0.26).max(0.))
                    > 0.24
                {
                    continue;
                }
                let shade = (26. + 34. * (1. - v)) as u32;
                let mut rgb = [shade, shade + 2, shade + 14];
                for (j, c) in [[81, 214, 255], [154, 132, 255], [255, 117, 160]]
                    .iter()
                    .enumerate()
                {
                    let p = u - 0.29 - j as f32 * 0.20;
                    let q = v - 0.52 + (j % 2) as f32 * 0.12;
                    let t = ((p * 0.15 - q * 0.34) / 0.1381).clamp(-0.5, 0.5);
                    if (p - t * 0.15).hypot(q + t * 0.34) < 0.079 {
                        rgb = *c;
                    }
                }
                for j in 0..3 {
                    rgba[j] += rgb[j];
                }
                rgba[3] += 1;
            }
            for c in &rgba[..3] {
                bytes.push((c / rgba[3].max(1)) as u8);
            }
            bytes.push((rgba[3] * 255 / 16) as u8);
        }
    }
    bytes
}
