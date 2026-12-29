//! Room landmarks. The workshop doubles as a spare workstation.
use super::mesh::Mesh;
use glam::{Vec3, vec3 as v};

const INK: u32 = 0x29364c;
const OAK: u32 = 0xa96c48;
const PAPER: u32 = 0xf1eadb;
const MINT: u32 = 0x74daba;
const SKY: u32 = 0x82bff5;
const CORAL: u32 = 0xf27f68;
const SUN: u32 = 0xf6c165;

fn display(m: &mut Mesh, p: Vec3, width: f32, background: u32) {
    m.block(p, v(width, 2.08, 0.2), INK);
    m.light(p + Vec3::Z * 0.11, v(width - 0.2, 1.87, 0.04), background);
    for side in [-1., 1.] {
        m.block(
            p + v(side * (width * 0.5 - 0.25), -0.86, 0.),
            v(0.1, 1.65, 0.1),
            INK,
        );
    }
}

fn leadership(m: &mut Mesh) {
    let panel = v(8., 1.99, 0.31);
    display(m, panel, 5., 0x213445);
    for (i, h) in [0.36, 0.6, 0.53, 0.89, 1.28].into_iter().enumerate() {
        let delta = v(-1.7 + i as f32 * 0.56, -0.67 + h / 2., 0.16);
        m.light(panel + delta, v(0.35, h, 0.03), MINT);
    }
    for y in [0.4, 0., -0.4] {
        m.light(panel + v(1.5, y, 0.16), v(1., 0.09, 0.03), SUN);
    }
    let table = v(12.8, 1., 4.15);
    m.block(table, v(2.25, 0.16, 3.65), 0x694332);
    m.block(table - Vec3::Y * 0.37, v(1.17, 0.72, 2.37), 0x423035);
    for side in [-1., 1.] {
        for end in [-1., 1.] {
            let seat = table + v(side * 1.45, -0.34, end * 0.9);
            m.block(seat, v(0.72, 0.7, 0.78), 0x3f4e58);
            m.block(
                seat + v(side * 0.31, 0.54, 0.),
                v(0.12, 0.64, 0.76),
                0x3f4e58,
            );
            m.block(
                table + v(side * 0.71, 0.1, end * 0.9),
                v(0.45, 0.025, 0.65),
                PAPER,
            );
        }
    }
}

fn operations(m: &mut Mesh) {
    for x in [10.2, 11.68] {
        let p = v(x, 1.69, 13.97);
        m.block(p, v(1.28, 2.76, 1.), INK);
        for row in 0..5 {
            let q = p + v(0., 1.05 - row as f32 * 0.47, 0.51);
            m.block(q, v(1.08, 0.36, 0.05), 0x151e30);
            m.light(q + v(-0.16, 0., 0.035), v(0.61, 0.06, 0.025), 0x49c6d9);
            m.light(q + v(0.36, 0., 0.035), v(0.09, 0.09, 0.025), MINT);
        }
    }
}

fn studio(m: &mut Mesh) {
    let p = v(22.4, 2., 0.49);
    display(m, p, 5.4, 0x38344d);
    for (i, c) in [CORAL, SUN, MINT, SKY, 0xbe92fa].into_iter().enumerate() {
        m.light(
            p + v(-1.97, 0.62 - i as f32 * 0.31, 0.16),
            v(0.63, 0.23, 0.025),
            c,
        );
    }
    m.light(p + v(0.46, 0., 0.16), v(3.3, 1.46, 0.025), PAPER);
    m.light(p + v(-0.43, 0.06, 0.19), v(1.12, 1., 0.02), CORAL);
    m.light(p + v(0.94, 0.31, 0.19), v(1.18, 0.26, 0.02), INK);
    m.light(p + v(0.82, -0.18, 0.19), v(0.94, 0.24, 0.02), 0x996acd);
}

pub(super) fn workshop(m: &mut Mesh) {
    let p = v(39.56, 0.99, 21.1);
    m.block(p - Vec3::Y * 0.34, v(2.45, 0.68, 1.4), INK);
    m.block(p, v(3.63, 0.14, 2.65), 0x476e62);
    for side in [-1., 1.] {
        m.block(p + v(0., 0.08, side * 0.97), v(3.62, 0.02, 0.2), PAPER);
        for x in [-0.78, 0.78] {
            m.ball(p + v(x, 0.34, side * 0.55), v(0.61, 0.61, 0.33), 0x192131);
        }
    }
    m.block(p + v(0., 0.48, 0.), v(2.56, 0.49, 1.08), CORAL);
    m.block(p + v(-0.14, 0.89, 0.), v(1.39, 0.39, 0.99), 0x29374a);
    m.block(p + v(-0.14, 1.12, 0.), v(1.33, 0.1, 1.), SUN);
    for z in [-0.33, 0.33] {
        m.light(p + v(1.29, 0.54, z), v(0.04, 0.14, 0.25), PAPER);
    }
}

fn testing(m: &mut Mesh) {
    let p = v(45., 1., 1.);
    m.block(p - Vec3::Y * 0.35, v(4.9, 0.69, 1.27), 0x586777);
    m.block(p, v(5.18, 0.12, 1.46), PAPER);
    for (x, w, h, c) in [
        (-1.83, 0.54, 1., SKY),
        (-0.7, 1.36, 0.86, MINT),
        (1.31, 1.85, 1.26, SKY),
    ] {
        let q = p + v(x, 0.13 + h / 2., 0.);
        m.block(q, v(w, h, 0.16), INK);
        m.light(q + Vec3::Z * 0.09, v(w - 0.13, h - 0.16, 0.025), c);
        m.block(q - Vec3::Y * (h / 2.), v(w * 0.8, 0.16, 0.62), INK);
    }
}

fn library(m: &mut Mesh) {
    let p = v(49.22, 0.4, 13.88);
    for side in [-1., 1.] {
        m.block(p + v(side * 1.89, 1.42, 0.), v(0.15, 3., 0.8), OAK);
    }
    for i in 0..4 {
        let shelf = p + Vec3::Y * (0.94 * i as f32);
        m.block(shelf, v(3.8, 0.14, 0.8), OAK);
        if i < 3 {
            for j in 0..8 {
                let h = 0.52 + (j * 2 + i) as f32 % 3. * 0.12;
                let c = [INK, PAPER, CORAL, SKY, 0x637966][(i + j) % 5];
                m.block(
                    shelf + v(-1.47 + j as f32 * 0.41, h / 2. + 0.07, 0.),
                    v(0.37, h, 0.63),
                    c,
                );
            }
        }
    }
}

pub fn furnish() -> Mesh {
    let mut m = Mesh::default();
    leadership(&mut m);
    operations(&mut m);
    studio(&mut m);
    testing(&mut m);
    library(&mut m);
    let board = v(55., 2., 0.53);
    display(&mut m, board, 5.5, 0xe8e7de);
    for (i, (width, c)) in [
        (2.4, INK),
        (3.5, 0x43806e),
        (1.9, 0x976152),
        (2.8, INK),
        (1.4, INK),
    ]
    .into_iter()
    .enumerate()
    {
        let x = -2.21 + width / 2. + if i == 0 || i == 4 { 0. } else { 0.45 };
        m.light(
            board + v(x, 0.56 - i as f32 * 0.28, 0.16),
            v(width, 0.105, 0.02),
            c,
        );
    }
    let board = v(29.23, 2., 13.42);
    display(&mut m, board, 4.52, 0x34475b);
    m.light(board + v(0., 0., 0.16), v(3.5, 0.065, 0.02), PAPER);
    for (i, c) in [MINT, MINT, SUN, SKY].into_iter().enumerate() {
        let q = board + v(i as f32 * 1.06 - 1.59, 0., 0.19);
        m.light(q, v(0.2, 0.2, 0.04), c);
        m.light(
            q + Vec3::Y * if i % 2 == 0 { 0.37 } else { -0.37 },
            v(0.72, 0.23, 0.03),
            c,
        );
    }
    m
}
