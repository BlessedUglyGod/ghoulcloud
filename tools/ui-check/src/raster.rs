use egui::{
    epaint::{Primitive, Vertex},
    ClippedPrimitive, Color32, ImageData, TextureId, TexturesDelta,
};
use std::collections::HashMap;

#[derive(Default)]
pub struct Textures(HashMap<TextureId, ([usize; 2], Vec<Color32>)>);
impl Textures {
    pub fn apply(&mut self, delta: &TexturesDelta) {
        for (id, d) in &delta.set {
            let (size, pixels) = match &d.image {
                ImageData::Color(i) => (i.size, i.pixels.clone()),
                ImageData::Font(i) => (i.size, i.srgba_pixels(None).collect()),
            };
            if let Some([x, y]) = d.pos {
                if let Some((oldsize, old)) = self.0.get_mut(id) {
                    for row in 0..size[1] {
                        let at = (y + row) * oldsize[0] + x;
                        if at + size[0] <= old.len() {
                            old[at..at + size[0]]
                                .copy_from_slice(&pixels[row * size[0]..(row + 1) * size[0]]);
                        }
                    }
                }
            } else {
                self.0.insert(*id, (size, pixels));
            }
        }
    }
    fn sample(&self, id: TextureId, u: f32, v: f32) -> [f32; 4] {
        let Some((size, p)) = self.0.get(&id) else {
            return [1.; 4];
        };
        let xx = (u * size[0] as f32 - 0.5).clamp(0., size[0] as f32 - 1.);
        let yy = (v * size[1] as f32 - 0.5).clamp(0., size[1] as f32 - 1.);
        let x = xx.floor() as usize;
        let y = yy.floor() as usize;
        let nx = (x + 1).min(size[0] - 1);
        let ny = (y + 1).min(size[1] - 1);
        let fx = xx - x as f32;
        let fy = yy - y as f32;
        let c = [
            p[y * size[0] + x].to_array(),
            p[y * size[0] + nx].to_array(),
            p[ny * size[0] + x].to_array(),
            p[ny * size[0] + nx].to_array(),
        ];
        std::array::from_fn(|i| {
            ((c[0][i] as f32 * (1. - fx) + c[1][i] as f32 * fx) * (1. - fy)
                + (c[2][i] as f32 * (1. - fx) + c[3][i] as f32 * fx) * fy)
                / 255.
        })
    }
}
pub fn render(tex: &Textures, shapes: &[ClippedPrimitive], w: u32, h: u32, out: &std::path::Path) {
    let mut px = vec![[9u8, 5, 13, 255]; (w * h) as usize];
    for prim in shapes {
        let Primitive::Mesh(mesh) = &prim.primitive else {
            continue;
        };
        let clip = prim.clip_rect;
        for ids in mesh.indices.chunks_exact(3) {
            let a = &mesh.vertices[ids[0] as usize];
            let b = &mesh.vertices[ids[1] as usize];
            let c = &mesh.vertices[ids[2] as usize];
            let edge = |a: &Vertex, b: &Vertex, x: f32, y: f32| {
                let (ax, ay) = (a.pos.x as f64, a.pos.y as f64);
                (b.pos.x as f64 - ax) * (y as f64 - ay) - (b.pos.y as f64 - ay) * (x as f64 - ax)
            };
            let area = edge(a, b, c.pos.x, c.pos.y);
            if area.abs() < 0.0001 {
                continue;
            }
            // The top-left rule assigns each pixel on a shared edge to exactly one triangle.
            let owns = |a: &Vertex, b: &Vertex| {
                let (a, b) = if area > 0. {
                    (a.pos, b.pos)
                } else {
                    (b.pos, a.pos)
                };
                b.y < a.y || b.y == a.y && b.x > a.x
            };
            let inclusive = [owns(b, c), owns(c, a), owns(a, b)];
            let x0 = a
                .pos
                .x
                .min(b.pos.x)
                .min(c.pos.x)
                .floor()
                .max(clip.min.x)
                .max(0.) as u32;
            let y0 = a
                .pos
                .y
                .min(b.pos.y)
                .min(c.pos.y)
                .floor()
                .max(clip.min.y)
                .max(0.) as u32;
            let x1 = a
                .pos
                .x
                .max(b.pos.x)
                .max(c.pos.x)
                .ceil()
                .min(clip.max.x)
                .min(w as f32)
                .max(0.) as u32;
            let y1 = a
                .pos
                .y
                .max(b.pos.y)
                .max(c.pos.y)
                .ceil()
                .min(clip.max.y)
                .min(h as f32)
                .max(0.) as u32;
            let colors = [a.color.to_array(), b.color.to_array(), c.color.to_array()];
            for y in y0..y1 {
                for x in x0..x1 {
                    let xx = x as f32 + 0.5;
                    let yy = y as f32 + 0.5;
                    let weights = [
                        edge(b, c, xx, yy) / area,
                        edge(c, a, xx, yy) / area,
                        edge(a, b, xx, yy) / area,
                    ];
                    if weights
                        .iter()
                        .zip(inclusive)
                        .any(|(&w, include)| w < 0. || w == 0. && !include)
                    {
                        continue;
                    }
                    let [wa, wb, wc] = weights.map(|w| w as f32);
                    let uv = a.uv.to_vec2() * wa + b.uv.to_vec2() * wb + c.uv.to_vec2() * wc;
                    let t = tex.sample(mesh.texture_id, uv.x, uv.y);
                    let rgba: [f32; 4] = std::array::from_fn(|i| {
                        (colors[0][i] as f32 * wa
                            + colors[1][i] as f32 * wb
                            + colors[2][i] as f32 * wc)
                            / 255.
                            * t[i]
                    });
                    let dst = &mut px[(y * w + x) as usize];
                    for k in 0..3 {
                        dst[k] = ((rgba[k] + dst[k] as f32 / 255. * (1. - rgba[3])).clamp(0., 1.)
                            * 255.)
                            .round() as u8;
                    }
                }
            }
        }
    }
    let bytes: Vec<u8> = px.into_iter().flatten().collect();
    image::save_buffer(out, &bytes, w, h, image::ColorType::Rgba8).expect("save UI preview");
}
