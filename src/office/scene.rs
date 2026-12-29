use super::{
    Activity, Target, Work,
    camera::screen,
    character::{self, Actor, Detail, Pose},
    furniture,
    mesh::Mesh,
    seating::Seating,
};
use crate::model::{ROOMS, Settings, Status};
use eframe::egui::{Pos2, Rect};
use glam::{Mat4, Vec3, vec3 as v};
use std::sync::Arc;

pub struct Person {
    pub key: Target,
    pub job: Option<usize>,
    pub head: Pos2,
    pub body: Pos2,
    pub height: f32,
    pub detail: Detail,
    pub visible: bool,
    actor: Actor<'static>,
    pose: Pose,
    parts: Mesh,
}

#[derive(Default)]
pub struct Scene {
    pub people: Vec<Person>,
    pub mesh: Arc<Mesh>,
    pub revision: u64,
    pub seating: Seating,
    occupied: Option<[u8; ROOMS.len()]>,
    desks: Mesh,
    projection: Option<(Mat4, Rect)>,
    changed: bool,
}
impl Scene {
    pub fn assemble(
        &mut self,
        cfg: &Settings,
        active: &[Activity],
        time: f32,
        following: Option<&Target>,
    ) {
        self.seating.sync(cfg, active, following);
        let mut occupied = [0; ROOMS.len()];
        let mut count = 0;
        for (index, desk, color) in self.seating.visible() {
            let role = &cfg.roles[index];
            occupied[role.room] |= 1 << desk.slot;
            let seat = desk.position();
            let mut jobs = active
                .iter()
                .enumerate()
                .filter(|(_, a)| a.name == role.name);
            let mut n = 0;
            loop {
                let current = jobs.next();
                if n > 0 && current.is_none() {
                    break;
                }
                let job = current.map(|(_, a)| a);
                let live = job.is_some_and(|a| a.status == Status::Running);
                let session = job.map(|a| a.session);
                let place = seat + v((n % 3) as f32 * 1.12, 0., (n / 3) as f32 * 1.06);
                let actor = Actor {
                    seat: place,
                    south: desk.south,
                    color,
                    route: &desk.route,
                    index,
                    vip: cfg.vip.contains(&role.room),
                    time: if live { time } else { 0. },
                    // Hold each pose across unrelated stream and input repaints.
                    elapsed: if live && time > 0. {
                        self.people
                            .get(count)
                            .filter(|p| p.key.session == session && p.actor.time == time)
                            .map_or_else(|| job.map_or(0., |a| a.elapsed), |p| p.actor.elapsed)
                    } else {
                        0.
                    },
                    status: job.map(|a| a.status.clone()),
                    work: job.map_or(Work::General, |a| a.work),
                };
                let job = current.map(|(i, _)| i);
                if let Some(prev) = self.people.get_mut(count)
                    && prev.key.name == role.name
                    && prev.key.session == session
                    && prev.actor == actor
                {
                    prev.job = job;
                } else {
                    let pose = character::pose(&actor);
                    let mut person = Person {
                        key: Target {
                            name: role.name.clone(),
                            session,
                        },
                        actor,
                        pose,
                        job,
                        visible: false,
                        head: Pos2::ZERO,
                        body: Pos2::ZERO,
                        height: 0.,
                        detail: Detail::Overview,
                        parts: Mesh::default(),
                    };
                    if let Some(prev) = self.people.get_mut(count) {
                        std::mem::swap(&mut person.parts, &mut prev.parts);
                        *prev = person;
                    } else {
                        self.people.push(person);
                    }
                    self.changed = true;
                }
                count += 1;
                n += 1;
            }
        }
        if self.occupied != Some(occupied) {
            furniture::arrange(&mut self.desks, &occupied);
            self.occupied = Some(occupied);
            self.changed = true;
        }
        self.changed |= self.people.len() != count;
        self.people.truncate(count);
    }

    pub fn locate(&self, target: &Target) -> Option<Vec3> {
        self.people
            .iter()
            .find(|p| target.matches(&p.key))
            .map(|p| p.pose.top())
    }
    pub fn project(&mut self, camera: Mat4, rect: Rect) {
        if !self.changed && self.projection == Some((camera, rect)) {
            return;
        }
        self.projection = Some((camera, rect));
        for p in &mut self.people {
            let top = p.pose.top();
            p.head = screen(camera, rect, top);
            p.body = screen(camera, rect, top - Vec3::Y * 0.91);
            p.height = 2. * p.head.distance(p.body);
            let visible = rect.expand(p.height.max(18.) * 1.3).contains(p.body);
            let detail = Detail::for_height(p.height);
            if visible && (!p.visible || p.detail != detail) {
                p.parts.boxes.clear();
                p.parts.round.clear();
                character::draw(&mut p.parts, &p.actor, p.pose, detail, &p.key.name);
                self.changed = true;
            }
            self.changed |= visible != p.visible;
            p.visible = visible;
            p.detail = detail;
        }
        if self.changed || self.revision == 0 {
            let mesh = Arc::make_mut(&mut self.mesh);
            mesh.boxes.clone_from(&self.desks.boxes);
            mesh.round.clone_from(&self.desks.round);
            mesh.fine.clear();
            for p in self.people.iter().filter(|p| p.visible) {
                mesh.boxes.extend_from_slice(&p.parts.boxes);
                if p.detail == Detail::Close {
                    mesh.fine.extend_from_slice(&p.parts.round);
                } else {
                    mesh.round.extend_from_slice(&p.parts.round);
                }
            }
            self.revision += 1;
            self.changed = false;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::office::world;

    fn add(cfg: &mut Settings, room: usize, seat: usize, name: &str) {
        let mut role = cfg.roles[1].clone();
        role.name = name.to_owned();
        role.room = room;
        role.seat = seat;
        cfg.roles.push(role);
    }

    #[test]
    fn new_desks_follow_the_room_plan_and_vacate_the_decorations() {
        let mut cfg = Settings::default();
        let mut scene = Scene::default();
        scene.assemble(&cfg, &[], 0., None);
        let spare = scene.desks.clone();
        let base = cfg.roles.len();
        add(&mut cfg, 1, 3, "local-reader");
        cfg.roles.last_mut().unwrap().private = true;
        add(&mut cfg, 7, 1, "analyst");
        add(&mut cfg, 7, 2, "planner");
        add(&mut cfg, 7, 3, "tester");
        add(&mut cfg, 3, 3, "artist");
        scene.assemble(&cfg, &[], 0., None);
        let reader = &scene
            .people
            .iter()
            .find(|p| p.key.name == "local-reader")
            .unwrap()
            .actor;
        assert_eq!(reader.seat, v(18.75, 0., 21.01));
        assert_eq!(reader.route.last(), Some(&[18.75, 21.01]));
        assert!(!reader.south);
        let displays = scene.desks.boxes.iter().filter(|i| {
            (i.matrix[12] - reader.seat.x).abs() < 1.
                && (i.matrix[14] - 20.07).abs() < 0.01
                && (i.matrix[13] - 1.59).abs() < 0.01
        });
        assert_eq!(displays.count(), 2);
        for (i, p) in scene.people.iter().enumerate() {
            assert!(p.actor.route.len() >= 2);
            assert!(
                scene.people[..i]
                    .iter()
                    .all(|q| q.actor.seat.distance(p.actor.seat) > 2.)
            );
        }
        assert!(
            scene
                .desks
                .round
                .iter()
                .all(|part| part.matrix[12] < 50. || part.matrix[13] < 0.5)
        );
        assert!(!scene.desks.boxes.iter().any(|part| part.matrix[0] == 3.63));
        cfg.roles.truncate(base);
        scene.assemble(&cfg, &[], 0., None);
        assert_eq!(scene.desks.round.len(), spare.round.len());
        assert_eq!(scene.desks.boxes.len(), spare.boxes.len());
    }

    #[test]
    fn full_room_keeps_every_member_reachable_after_reactivation_and_moves() {
        let mut cfg = Settings::default();
        let mut scene = Scene::default();
        let original = cfg.roles.pop().unwrap();
        assert_eq!(original.name, "backend-dev");
        add(&mut cfg, 7, 0, "replacement");
        add(&mut cfg, 7, 0, "legacy-duplicate");
        add(&mut cfg, 7, 63, "sparse");
        cfg.roles.push(original);
        scene.assemble(&cfg, &[], 0., None);
        let room = world::ROOMS.iter().find(|r| r.index == Some(7)).unwrap();
        for n in 4..64 {
            add(&mut cfg, 7, n, &format!("member-{n}"));
        }
        scene.assemble(&cfg, &[], 0., None);
        let groups = scene.seating.groups[7];
        assert_eq!(groups.count, 16);
        assert_eq!(groups.page, 15);
        let mut seen = std::collections::HashSet::new();
        for page in 0..groups.count {
            scene.seating.groups[7].page = page;
            scene.assemble(&cfg, &[], 0., None);
            let mut sites = Vec::new();
            for p in scene.people.iter().filter(|p| room.contains(p.actor.seat)) {
                assert!(!sites.contains(&p.actor.seat));
                sites.push(p.actor.seat);
                assert!(seen.insert(p.key.name.clone()));
            }
            assert_eq!(sites.len(), 4);
        }
        assert_eq!(seen.len(), 64);
        let target = Target {
            name: "backend-dev".into(),
            session: None,
        };
        scene.assemble(&cfg, &[], 0., Some(&target));
        assert_eq!(scene.seating.groups[7].page, 0);
        assert!(scene.locate(&target).is_some());
        cfg.roles.last_mut().unwrap().room = 2;
        scene.assemble(&cfg, &[], 0., None);
        let moved = scene
            .people
            .iter()
            .find(|p| p.key.name == "member-63")
            .unwrap();
        assert!(!room.contains(moved.actor.seat));
    }

    #[test]
    fn stream_keeps_the_pose_and_follow_identifies_each_session() {
        let mut scene = Scene::default();
        let cfg = Settings::default();
        let mut jobs = [101, 102].map(|session| Activity {
            name: "lead".to_owned(),
            session,
            parent: None,
            status: Status::Running,
            elapsed: 12.,
            task: String::new(),
            work: Work::Testing,
        });
        let rect = Rect::from_min_size(Pos2::ZERO, eframe::egui::vec2(1102., 824.));
        let camera = Mat4::perspective_rh_gl(0.52, rect.aspect_ratio(), 0.3, 440.)
            * Mat4::look_at_rh(v(65., 82., 85.), v(30., 0., 12.), Vec3::Y);
        scene.assemble(&cfg, &jobs, 1., None);
        scene.project(camera, rect);
        let before = scene.revision;
        let parent = Target {
            name: "lead".to_owned(),
            session: Some(101),
        };
        let child = Target {
            name: "lead".to_owned(),
            session: Some(102),
        };
        assert_ne!(
            scene.locate(&parent).unwrap(),
            scene.locate(&child).unwrap()
        );
        jobs[0].elapsed += 0.1;
        scene.assemble(&cfg, &jobs, 1., None);
        scene.project(camera, rect);
        assert_eq!(scene.revision, before);
        jobs[1].status = Status::Waiting;
        scene.assemble(&cfg, &jobs, 1., None);
        scene.project(camera, rect);
        assert!(scene.revision > before);
        for p in &scene.people {
            assert_eq!(p.detail, Detail::Overview);
            assert!((8..=10).contains(&p.parts.round.len()));
        }
        let groups = world::batches();
        let static_triangles: usize = groups
            .iter()
            .enumerate()
            .map(|(i, g)| g.len() * super::super::mesh::vertices(i).len() / 3)
            .sum();
        eprintln!(
            "Static instances {}, triangles {static_triangles}",
            groups.iter().map(Vec::len).sum::<usize>()
        );
        assert!(static_triangles < 50_000);
    }
}
