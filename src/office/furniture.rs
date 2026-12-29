use super::{
    interior,
    mesh::Mesh,
    world::{self, SEATS, Seat},
};
use std::sync::LazyLock;

// Copy the original day/night desk materials, chair and screens once. Only
// the three styles and the loose beanbags need to survive the asset scan.
struct Furniture {
    operations: Mesh,
    north: Mesh,
    south: Mesh,
    spare: Mesh,
}

static FURNITURE: LazyLock<Furniture> = LazyLock::new(|| {
    let mut furniture = Furniture {
        operations: Mesh::default(),
        north: Mesh::default(),
        south: Mesh::default(),
        spare: Mesh::default(),
    };
    let mut templates = [
        (
            world::workstation(1, 0).position(),
            &mut furniture.operations,
        ),
        (world::workstation(2, 0).position(), &mut furniture.north),
        (world::workstation(7, 0).position(), &mut furniture.south),
    ];
    for (shape, mut part, beanbag) in world::parts() {
        if beanbag {
            furniture.spare.round.push(part);
            continue;
        }
        let [x, y, z] = [part.matrix[12], part.matrix[13], part.matrix[14]];
        if !(0.315..2.).contains(&y) {
            continue;
        }
        for (anchor, mesh) in &mut templates {
            if (x - anchor.x).abs() > 1.34 || (z - anchor.z).abs() > 1.18 {
                continue;
            }
            part.matrix[12] -= anchor.x;
            part.matrix[14] -= anchor.z;
            if shape == 1 {
                mesh.round.push(part);
            } else {
                // The dynamic batch uses boxes for the cup and chair stem.
                if shape == 3 {
                    part.matrix[0] *= 2.;
                    part.matrix[10] *= 2.;
                }
                mesh.boxes.push(part);
            }
            break;
        }
    }
    furniture
});

fn desk(mesh: &mut Mesh, seat: &Seat) {
    let template = if seat.room == 1 {
        &FURNITURE.operations
    } else if seat.south {
        &FURNITURE.south
    } else {
        &FURNITURE.north
    };
    let p = seat.position();
    for (out, parts) in [
        (&mut mesh.boxes, &template.boxes),
        (&mut mesh.round, &template.round),
    ] {
        out.extend(parts.iter().copied().map(|mut part| {
            part.matrix[12] += p.x;
            part.matrix[14] += p.z;
            part
        }));
    }
}

pub fn arrange(mesh: &mut Mesh, occupied: &[u8; crate::model::ROOMS.len()]) {
    mesh.boxes.clear();
    mesh.round.clear();
    for seat in SEATS.iter().filter(|s| s.name.is_empty()) {
        if occupied[seat.room] & (1 << seat.slot) != 0 {
            desk(mesh, seat);
        } else if seat.room == 3 && seat.slot == 3 {
            interior::workshop(mesh);
        } else {
            let p = seat.position();
            mesh.round
                .extend(FURNITURE.spare.round.iter().filter(|part| {
                    (part.matrix[12] - p.x).abs() < 0.1 && (part.matrix[14] - p.z).abs() < 1.
                }));
        }
    }
}
