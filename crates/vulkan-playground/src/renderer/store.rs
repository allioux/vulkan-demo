use std::marker::PhantomData;
use std::sync::atomic::{AtomicU64, Ordering};

use crate::scene::ResourceId;

static NEXT_OWNER_ID: AtomicU64 = AtomicU64::new(1);

fn allocate_owner_id() -> u64 {
    NEXT_OWNER_ID
        .try_update(Ordering::Relaxed, Ordering::Relaxed, |owner| {
            owner.checked_add(1)
        })
        .expect("resource store owner ID space exhausted")
}

pub(crate) struct ResourceStore<I, T> {
    // Prevents identical slot/generation pairs from different renderers from aliasing.
    owner: u64,
    slots: Vec<Slot<T>>,
    free_indices: Vec<usize>,
    marker: PhantomData<fn() -> I>,
}

struct Slot<T> {
    generation: u64,
    value: Option<T>,
}

impl<I: ResourceId, T> ResourceStore<I, T> {
    pub(crate) fn new() -> Self {
        Self {
            owner: allocate_owner_id(),
            slots: Vec::new(),
            free_indices: Vec::new(),
            marker: PhantomData,
        }
    }

    pub(crate) fn insert(&mut self, value: T) -> I {
        let owner = self.owner;
        if let Some(index) = self.free_indices.pop() {
            let slot = &mut self.slots[index];
            debug_assert!(slot.value.is_none());
            slot.generation = slot
                .generation
                .checked_add(1)
                .expect("resource generation overflow");
            slot.value = Some(value);
            I::from_parts(index, slot.generation, owner)
        } else {
            let index = self.slots.len();
            self.slots.push(Slot {
                generation: 0,
                value: Some(value),
            });
            I::from_parts(index, 0, owner)
        }
    }

    pub(crate) fn get(&self, id: I) -> Option<&T> {
        if id.owner() != self.owner {
            return None;
        }
        let slot = self.slots.get(id.index())?;
        if slot.generation != id.generation() {
            return None;
        }
        slot.value.as_ref()
    }

    pub(crate) fn get_mut(&mut self, id: I) -> Option<&mut T> {
        if id.owner() != self.owner {
            return None;
        }
        let slot = self.slots.get_mut(id.index())?;
        if slot.generation != id.generation() {
            return None;
        }
        slot.value.as_mut()
    }

    pub(crate) fn iter(&self) -> impl Iterator<Item = (I, &T)> + '_ {
        self.slots.iter().enumerate().filter_map(|(index, slot)| {
            let value = slot.value.as_ref()?;
            Some((I::from_parts(index, slot.generation, self.owner), value))
        })
    }

    pub(crate) fn values_mut(&mut self) -> impl Iterator<Item = &mut T> + '_ {
        self.slots.iter_mut().filter_map(|slot| slot.value.as_mut())
    }

    pub(crate) fn remove(&mut self, id: I) -> Option<T> {
        if id.owner() != self.owner {
            return None;
        }
        let index = id.index();
        let slot = self.slots.get_mut(index)?;
        if slot.generation != id.generation() {
            return None;
        }
        let value = slot.value.take()?;
        self.free_indices.push(index);
        Some(value)
    }

    pub(crate) fn len(&self) -> usize {
        self.slots
            .iter()
            .filter(|slot| slot.value.is_some())
            .count()
    }
}

#[cfg(test)]
mod tests {
    use crate::scene::{MeshId, ResourceId, ShaderProgramId, TextureId};

    use super::*;

    #[test]
    fn stores_and_retrieves_values_by_typed_id() {
        let mut meshes = ResourceStore::<MeshId, String>::new();
        let first = meshes.insert("first".to_owned());
        let second = meshes.insert("second".to_owned());

        assert_ne!(first, second);
        assert_eq!(meshes.get(first).map(String::as_str), Some("first"));
        assert_eq!(meshes.get(second).map(String::as_str), Some("second"));
        assert_eq!(meshes.len(), 2);
    }

    #[test]
    fn rejects_invalid_and_stale_ids() {
        let mut textures = ResourceStore::<TextureId, String>::new();
        let invalid = TextureId::from_parts(99, 0, textures.owner);
        assert!(textures.get(invalid).is_none());
        assert!(textures.remove(invalid).is_none());

        let stale = textures.insert("old".to_owned());
        assert_eq!(stale.generation(), 0);
        assert_eq!(textures.remove(stale).as_deref(), Some("old"));
        assert!(textures.get(stale).is_none());
        assert!(textures.remove(stale).is_none());

        let replacement = textures.insert("new".to_owned());
        assert_eq!(replacement.index(), stale.index());
        assert_eq!(replacement.generation(), 1);
        assert_eq!(replacement.owner(), stale.owner());
        assert_ne!(replacement, stale);
        assert!(textures.get(stale).is_none());
        assert_eq!(textures.get(replacement).map(String::as_str), Some("new"));
        assert_eq!(textures.len(), 1);
    }

    #[test]
    fn shader_program_ids_are_generation_safe() {
        let mut programs = ResourceStore::<ShaderProgramId, &str>::new();
        let old = programs.insert("old");
        assert_eq!(programs.remove(old), Some("old"));
        let new = programs.insert("new");

        assert_eq!(new.index(), old.index());
        assert_ne!(new.generation(), old.generation());
        assert!(programs.get(old).is_none());
        assert_eq!(programs.get(new), Some(&"new"));
    }

    #[test]
    fn rejects_ids_from_another_store() {
        let mut first = ResourceStore::<MeshId, String>::new();
        let mut second = ResourceStore::<MeshId, String>::new();
        let first_id = first.insert("first".to_owned());
        let second_id = second.insert("second".to_owned());

        assert_eq!(first_id.index(), second_id.index());
        assert_eq!(first_id.generation(), second_id.generation());
        assert_ne!(first_id.owner(), second_id.owner());
        assert_ne!(first_id, second_id);
        assert!(second.get(first_id).is_none());
        assert!(second.get_mut(first_id).is_none());
        assert!(second.remove(first_id).is_none());
        assert_eq!(first.get(first_id).map(String::as_str), Some("first"));
        assert_eq!(second.get(second_id).map(String::as_str), Some("second"));
    }

    #[test]
    fn iterates_only_occupied_slots() {
        let mut meshes = ResourceStore::<MeshId, &str>::new();
        let first = meshes.insert("first");
        let removed = meshes.insert("removed");
        let third = meshes.insert("third");
        assert_eq!(meshes.remove(removed), Some("removed"));

        let entries: Vec<_> = meshes
            .iter()
            .map(|(id, value)| (id.index(), *value))
            .collect();
        assert_eq!(
            entries,
            vec![(first.index(), "first"), (third.index(), "third")]
        );
    }
}
