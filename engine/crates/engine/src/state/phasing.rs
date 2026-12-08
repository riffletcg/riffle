//! Phasing (702.26): a permanent that phases out is treated as though it does not exist
//! until it phases in. It stays on the battlefield, the same object, but is kept off the
//! battlefield's list, so that nothing which looks at the battlefield finds it.

use super::{Game, ObjectId, Target};

impl Game {
    /// The permanents that have phased out.
    pub fn phased_out(&self) -> &[ObjectId] {
        &self.phased
    }

    /// Phase a permanent out, and with it, indirectly, every permanent attached to it
    /// (702.26g). It leaves combat (702.26b).
    pub fn phase_out(&mut self, id: ObjectId) {
        self.phase_out_with(id, None);
    }

    fn phase_out_with(&mut self, id: ObjectId, host: Option<ObjectId>) {
        if !self.battlefield.contains(&id) {
            return;
        }
        let attached: Vec<ObjectId> = self
            .objects()
            .filter(|object| {
                object.attached_to == Some(Target::Object(id))
                    && self.battlefield.contains(&object.id)
            })
            .map(|object| object.id)
            .collect();
        // Who controlled it as it phased out says when it phases in.
        let controller = self
            .derived()
            .objects
            .get(&id)
            .map(|chars| chars.controller);
        self.touch();
        self.battlefield.retain(|held| *held != id);
        self.phased.push(id);
        if let Some(object) = self.objects.get_mut(id) {
            object.held_by = controller.unwrap_or(object.held_by);
            object.phased_out = true;
            object.rare_mut().phased_with = host;
            (object.attacking, object.blocked) = (None, false);
            object.blocking.clear();
        }
        for other in attached {
            self.phase_out_with(other, Some(id));
        }
    }

    /// Phase a permanent in, with the permanents that phased out with it, back where they
    /// were on the battlefield's list (702.26c).
    pub fn phase_in(&mut self, id: ObjectId) {
        if !self.phased.contains(&id) {
            return;
        }
        let with: Vec<ObjectId> = self
            .phased
            .iter()
            .copied()
            .filter(|other| {
                self.object(*other)
                    .is_some_and(|o| o.rare().phased_with == Some(id))
            })
            .collect();
        self.touch();
        self.phased.retain(|held| *held != id);
        // The battlefield's list is in the order objects arrived, which is their numbers'.
        let place = self.battlefield.partition_point(|held| *held < id);
        self.battlefield.insert(place, id);
        if let Some(object) = self.objects.get_mut(id) {
            object.phased_out = false;
            if let Some(rare) = object.rare.as_mut() {
                rare.phased_with = None;
            }
        }
        for other in with {
            self.phase_in(other);
        }
    }
}
