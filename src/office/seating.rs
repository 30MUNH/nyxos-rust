use super::{
    Activity, Target,
    world::{self, DESKS, Seat},
};
use crate::model::{DIRECT, ROOMS, Role, Settings};

#[derive(Clone, Copy, Default)]
pub struct Groups {
    pub page: usize,
    pub count: usize,
}

struct Member {
    index: usize,
    name: String,
    room: usize,
    requested: usize,
    page: usize,
    desk: &'static Seat,
    color: u32,
}

#[derive(Default)]
pub struct Seating {
    members: Vec<Member>,
    pub groups: [Groups; ROOMS.len()],
    current: Option<u64>,
}

impl Seating {
    // Imported teams may have sparse or duplicate numbers. Reserve the original
    // desks first, then pack each visible group without changing saved profiles.
    fn rebuild(&mut self, roles: &[Role]) {
        let mut members = Vec::new();
        for (index, role) in roles.iter().enumerate().filter(|(_, r)| r.name != DIRECT) {
            let original = world::SEATS.iter().find(|s| s.name == role.name);
            let desk = original
                .filter(|s| s.room == role.room)
                .unwrap_or_else(|| world::workstation(role.room, role.seat % DESKS));
            members.push(Member {
                index,
                name: role.name.clone(),
                room: role.room,
                requested: role.seat,
                page: 0,
                desk,
                color: original.map_or(0x9e85ff, |s| s.color),
            });
        }
        for (room, group) in self.groups.iter_mut().enumerate() {
            let mut roster: Vec<_> = members.iter_mut().filter(|m| m.room == room).collect();
            roster.sort_by_key(|m| (m.desk.name != m.name, m.requested));
            group.count = roster.len().div_ceil(DESKS);
            group.page = group.page.min(group.count.saturating_sub(1));
            for (page, chunk) in roster.chunks_mut(DESKS).enumerate() {
                let mut used = [false; DESKS];
                for member in chunk {
                    if used[member.desk.slot] {
                        let slot = used.iter().position(|taken| !taken).unwrap();
                        member.desk = world::workstation(room, slot);
                    }
                    used[member.desk.slot] = true;
                    member.page = page;
                    if !self.members.is_empty()
                        && !self
                            .members
                            .iter()
                            .any(|m| m.name == member.name && m.room == room)
                    {
                        group.page = page;
                    }
                }
            }
        }
        self.members = members;
    }

    fn reveal(&mut self, name: &str) {
        if let Some(member) = self.members.iter().find(|m| m.name == name) {
            self.groups[member.room].page = member.page;
        }
    }

    pub fn sync(&mut self, cfg: &Settings, jobs: &[Activity], following: Option<&Target>) {
        let roles = cfg
            .roles
            .iter()
            .enumerate()
            .filter(|(_, r)| r.name != DIRECT)
            .map(|(i, r)| (i, &r.name, r.room, r.seat));
        let cached = self
            .members
            .iter()
            .map(|m| (m.index, &m.name, m.room, m.requested));
        if !roles.eq(cached) {
            self.rebuild(&cfg.roles);
        }
        if self.current != cfg.current {
            self.current = cfg.current;
            if let Some(job) = jobs.iter().find(|j| Some(j.session) == cfg.current) {
                self.reveal(&job.name);
            }
        }
        if let Some(target) = following {
            self.reveal(&target.name);
        }
    }

    pub fn visible(&self) -> impl Iterator<Item = (usize, &'static Seat, u32)> {
        self.members
            .iter()
            .filter(|m| self.groups[m.room].page == m.page)
            .map(|m| (m.index, m.desk, m.color))
    }
}
