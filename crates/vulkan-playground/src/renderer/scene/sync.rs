use std::collections::{HashMap, HashSet};

use crate::scene::{NodeId, ObjectDesc, ObjectId, ResourceId, Scene, Transform as SceneTransform};

#[derive(Clone, Copy, Debug)]
pub(crate) struct SceneBinding {
    pub(crate) object: ObjectId,
    pub(crate) desc: ObjectDesc,
}

#[derive(Debug, Default, PartialEq)]
pub(crate) struct SceneSyncPlan {
    pub(crate) removals: Vec<NodeId>,
    pub(crate) upserts: Vec<(NodeId, ObjectDesc)>,
}

/// Backend operations used by the CPU synchronization driver.
///
/// Implementations deliberately do not update [`SceneSync`]; the driver owns binding and draw
/// order tracking so those invariants can be tested without Vulkan objects.
pub(crate) trait SceneOps {
    type Error;

    fn create_object(&mut self, desc: ObjectDesc) -> Result<ObjectId, Self::Error>;
    fn destroy_object(&mut self, id: ObjectId) -> Result<(), Self::Error>;
    fn set_object_transform(
        &mut self,
        id: ObjectId,
        transform: SceneTransform,
    ) -> Result<(), Self::Error>;
}

/// Tracks CPU-node bindings and the submission order of all active GPU objects.
pub(crate) struct SceneSync {
    bindings: HashMap<NodeId, SceneBinding>,
    scene_order: Vec<NodeId>,
    object_order: Vec<ObjectId>,
}

impl SceneSync {
    pub(crate) fn new() -> Self {
        Self {
            bindings: HashMap::new(),
            scene_order: Vec::new(),
            object_order: Vec::new(),
        }
    }

    pub(crate) fn plan(&self, scene: &Scene) -> SceneSyncPlan {
        let previous: HashMap<NodeId, ObjectDesc> = self
            .bindings
            .iter()
            .map(|(id, binding)| (*id, binding.desc))
            .collect();
        let mut removals: Vec<NodeId> = previous
            .keys()
            .filter(|id| scene.node(**id).is_none())
            .copied()
            .collect();
        removals.sort_by_key(|id| (id.index(), id.generation(), id.owner()));

        let upserts = scene
            .nodes()
            .filter_map(|(id, desc)| {
                if previous.get(&id).copied() == Some(*desc) {
                    None
                } else {
                    Some((id, *desc))
                }
            })
            .collect();

        SceneSyncPlan { removals, upserts }
    }

    pub(crate) fn binding(&self, id: NodeId) -> Option<SceneBinding> {
        self.bindings.get(&id).copied()
    }

    pub(crate) fn remove_binding(&mut self, id: NodeId) -> Option<SceneBinding> {
        self.bindings.remove(&id)
    }

    pub(crate) fn insert_binding(&mut self, id: NodeId, object: ObjectId, desc: ObjectDesc) {
        let previous = self.bindings.insert(id, SceneBinding { object, desc });
        debug_assert!(previous.is_none(), "scene node binding already exists");
    }

    pub(crate) fn update_binding(&mut self, id: NodeId, desc: ObjectDesc) {
        self.bindings
            .get_mut(&id)
            .expect("updated scene node must have a binding")
            .desc = desc;
    }

    pub(crate) fn track_object(&mut self, object: ObjectId) {
        debug_assert!(!self.object_order.contains(&object));
        let scene_objects: HashSet<ObjectId> = self
            .bindings
            .values()
            .map(|binding| binding.object)
            .collect();
        let position = self
            .object_order
            .iter()
            .position(|candidate| {
                !scene_objects.contains(candidate) && candidate.index() > object.index()
            })
            .unwrap_or(self.object_order.len());
        self.object_order.insert(position, object);
    }

    pub(crate) fn untrack_object(&mut self, object: ObjectId) {
        self.object_order.retain(|candidate| *candidate != object);
    }

    /// Applies the CPU scene's current order without moving directly created objects.
    /// Unbound nodes are skipped so completed changes can be ordered after a partial sync.
    pub(crate) fn finish_scene(&mut self, scene: &Scene) {
        self.scene_order = scene.nodes().map(|(id, _)| id).collect();
        let ordered_objects: Vec<_> = self
            .scene_order
            .iter()
            .filter_map(|id| self.bindings.get(id))
            .map(|binding| binding.object)
            .collect();
        let scene_objects: HashSet<ObjectId> = ordered_objects.iter().copied().collect();
        let mut ordered_objects = ordered_objects.into_iter();
        let object_order = self
            .object_order
            .iter()
            .map(|object| {
                if scene_objects.contains(object) {
                    ordered_objects
                        .next()
                        .expect("scene order and GPU bindings must have the same length")
                } else {
                    *object
                }
            })
            .collect::<Vec<_>>();
        debug_assert!(ordered_objects.next().is_none());
        self.object_order = object_order;
    }

    pub(crate) fn object_order(&self) -> &[ObjectId] {
        &self.object_order
    }
}

/// Applies a CPU scene through a small backend interface and always restores the order of
/// completed bindings, including when a later operation fails.
pub(crate) fn sync_scene<O: SceneOps>(
    ops: &mut O,
    sync: &mut SceneSync,
    scene: &Scene,
) -> Result<(), O::Error> {
    let result = apply_scene_sync(ops, sync, scene);
    sync.finish_scene(scene);
    result
}

fn apply_scene_sync<O: SceneOps>(
    ops: &mut O,
    sync: &mut SceneSync,
    scene: &Scene,
) -> Result<(), O::Error> {
    let plan = sync.plan(scene);

    for node in plan.removals {
        let Some(binding) = sync.binding(node) else {
            continue;
        };
        ops.destroy_object(binding.object)?;
        sync.untrack_object(binding.object);
        let _ = sync.remove_binding(node);
    }

    for (node, desc) in plan.upserts {
        match sync.binding(node) {
            Some(binding)
                if binding.desc.mesh == desc.mesh && binding.desc.material == desc.material =>
            {
                if binding.desc.transform != desc.transform {
                    ops.set_object_transform(binding.object, desc.transform)?;
                }
                sync.update_binding(node, desc);
            }
            Some(binding) => {
                ops.destroy_object(binding.object)?;
                sync.untrack_object(binding.object);
                let _ = sync.remove_binding(node);
                let object = ops.create_object(desc)?;
                sync.track_object(object);
                sync.insert_binding(node, object, desc);
            }
            None => {
                let object = ops.create_object(desc)?;
                sync.track_object(object);
                sync.insert_binding(node, object, desc);
            }
        }
    }

    Ok(())
}

impl Default for SceneSync {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use crate::scene::{MaterialId, MeshId, Transform};

    use super::*;

    use crate::scene::store::ResourceStore;

    fn desc_with_mesh(marker: f32, mesh_index: usize) -> ObjectDesc {
        ObjectDesc {
            mesh: MeshId::from_parts(mesh_index, 0, 1),
            material: MaterialId::from_parts(0, 0, 1),
            transform: Transform {
                model: [[marker; 4]; 4],
            },
        }
    }

    fn desc(marker: f32) -> ObjectDesc {
        desc_with_mesh(marker, 0)
    }

    fn object_id(index: usize) -> ObjectId {
        ObjectId::from_parts(index, 0, 99)
    }

    #[derive(Debug, PartialEq)]
    enum FakeError {
        InvalidMesh,
        InvalidObject,
    }

    struct FakeOps {
        objects: ResourceStore<ObjectId, ObjectDesc>,
        fail_mesh: Option<MeshId>,
        create_attempts: usize,
        created: usize,
        destroyed: usize,
        transform_updates: usize,
    }

    impl FakeOps {
        fn new() -> Self {
            Self {
                objects: ResourceStore::new(),
                fail_mesh: None,
                create_attempts: 0,
                created: 0,
                destroyed: 0,
                transform_updates: 0,
            }
        }
    }

    impl SceneOps for FakeOps {
        type Error = FakeError;

        fn create_object(&mut self, desc: ObjectDesc) -> Result<ObjectId, Self::Error> {
            self.create_attempts += 1;
            if self.fail_mesh == Some(desc.mesh) {
                return Err(FakeError::InvalidMesh);
            }
            let id = self.objects.insert(desc);
            self.created += 1;
            Ok(id)
        }

        fn destroy_object(&mut self, id: ObjectId) -> Result<(), Self::Error> {
            self.objects.remove(id).ok_or(FakeError::InvalidObject)?;
            self.destroyed += 1;
            Ok(())
        }

        fn set_object_transform(
            &mut self,
            id: ObjectId,
            transform: Transform,
        ) -> Result<(), Self::Error> {
            let object = self.objects.get_mut(id).ok_or(FakeError::InvalidObject)?;
            object.transform = transform;
            self.transform_updates += 1;
            Ok(())
        }
    }

    #[test]
    fn plans_add_update_remove_and_noop() {
        let mut scene = Scene::new();
        let mut sync = SceneSync::new();
        let first = scene.add_node(desc(1.0));
        let second = scene.add_node(desc(2.0));

        let plan = sync.plan(&scene);
        assert!(plan.removals.is_empty());
        assert_eq!(plan.upserts, vec![(first, desc(1.0)), (second, desc(2.0))]);

        for (index, (node, desc)) in plan.upserts.into_iter().enumerate() {
            let object = object_id(index);
            sync.track_object(object);
            sync.insert_binding(node, object, desc);
        }
        sync.finish_scene(&scene);
        assert_eq!(sync.plan(&scene), SceneSyncPlan::default());

        *scene.transform_mut(first).expect("first node exists") = desc(3.0).transform;
        let plan = sync.plan(&scene);
        assert!(plan.removals.is_empty());
        assert_eq!(plan.upserts, vec![(first, desc(3.0))]);

        sync.update_binding(first, desc(3.0));
        assert_eq!(sync.plan(&scene), SceneSyncPlan::default());

        scene.remove_node(first);
        let plan = sync.plan(&scene);
        assert_eq!(plan.removals, vec![first]);
        assert!(plan.upserts.is_empty());
    }

    #[test]
    fn plans_slot_reuse_as_remove_and_add() {
        let mut scene = Scene::new();
        let mut sync = SceneSync::new();
        let old = scene.add_node(desc(1.0));
        let old_object = object_id(0);
        sync.track_object(old_object);
        sync.insert_binding(old, old_object, desc(1.0));
        sync.finish_scene(&scene);

        scene.remove_node(old);
        let new = scene.add_node(desc(2.0));
        let plan = sync.plan(&scene);
        assert_ne!(old, new);
        assert_eq!(plan.removals, vec![old]);
        assert_eq!(plan.upserts, vec![(new, desc(2.0))]);
    }

    #[test]
    fn preserves_direct_object_positions_and_scene_order() {
        let mut scene = Scene::new();
        let mut sync = SceneSync::new();
        let first = scene.add_node(desc(1.0));
        let second = scene.add_node(desc(2.0));
        let third = scene.add_node(desc(3.0));
        let first_object = object_id(0);
        let second_object = object_id(1);
        let third_object = object_id(2);
        let direct_object = object_id(3);

        sync.insert_binding(first, first_object, desc(1.0));
        sync.insert_binding(second, second_object, desc(2.0));
        sync.insert_binding(third, third_object, desc(3.0));
        sync.track_object(second_object);
        sync.track_object(direct_object);
        sync.track_object(third_object);
        sync.track_object(first_object);
        let direct_position = sync
            .object_order()
            .iter()
            .position(|object| *object == direct_object)
            .expect("direct object is tracked");
        sync.finish_scene(&scene);

        assert_eq!(
            sync.object_order()
                .iter()
                .position(|object| *object == direct_object),
            Some(direct_position)
        );
        assert_eq!(
            sync.object_order(),
            &[first_object, second_object, third_object, direct_object]
        );

        sync.untrack_object(direct_object);
        assert_eq!(
            sync.object_order(),
            &[first_object, second_object, third_object]
        );
    }

    #[test]
    fn reorders_scene_nodes_after_slot_reuse() {
        let mut scene = Scene::new();
        let mut sync = SceneSync::new();
        let first = scene.add_node(desc(1.0));
        let second = scene.add_node(desc(2.0));
        let third = scene.add_node(desc(3.0));
        let first_object = object_id(0);
        let second_object = object_id(1);
        let third_object = object_id(2);

        for (node, object, desc) in [
            (first, first_object, desc(1.0)),
            (second, second_object, desc(2.0)),
            (third, third_object, desc(3.0)),
        ] {
            sync.track_object(object);
            sync.insert_binding(node, object, desc);
        }
        sync.finish_scene(&scene);

        scene.remove_node(second);
        sync.untrack_object(second_object);
        let _ = sync.remove_binding(second);

        let replacement = scene.add_node(desc(4.0));
        let replacement_object = ObjectId::from_parts(1, 1, 99);
        sync.track_object(replacement_object);
        sync.insert_binding(replacement, replacement_object, desc(4.0));
        sync.finish_scene(&scene);

        assert_eq!(
            sync.object_order(),
            &[first_object, replacement_object, third_object]
        );
    }

    #[test]
    fn reorders_completed_changes_with_unbound_nodes_and_direct_objects() {
        let mut scene = Scene::new();
        let mut sync = SceneSync::new();
        let first = scene.add_node(desc(1.0));
        let second = scene.add_node(desc(2.0));
        let first_object = object_id(0);
        let second_object = object_id(1);
        let direct_object = object_id(2);

        for (node, object, marker) in [(first, first_object, 1.0), (second, second_object, 2.0)] {
            sync.track_object(object);
            sync.insert_binding(node, object, desc(marker));
        }
        sync.track_object(direct_object);
        sync.finish_scene(&scene);

        scene.remove_node(first);
        let replacement = scene.add_node(desc(3.0));
        let unbound = scene.add_node(desc(4.0));

        // Simulate a successful removal and replacement followed by a failed upsert for
        // `unbound`. The completed changes must still be put in CPU scene order.
        sync.untrack_object(first_object);
        let _ = sync.remove_binding(first);
        let replacement_object = ObjectId::from_parts(0, 1, 99);
        sync.track_object(replacement_object);
        sync.insert_binding(replacement, replacement_object, desc(3.0));
        assert_eq!(
            sync.object_order(),
            &[second_object, replacement_object, direct_object]
        );

        sync.finish_scene(&scene);
        assert_eq!(
            sync.object_order(),
            &[replacement_object, second_object, direct_object]
        );

        // A retry binds the previously failed node without moving the direct object.
        let unbound_object = object_id(3);
        sync.track_object(unbound_object);
        sync.insert_binding(unbound, unbound_object, desc(4.0));
        sync.finish_scene(&scene);
        assert_eq!(
            sync.object_order(),
            &[
                replacement_object,
                second_object,
                direct_object,
                unbound_object,
            ]
        );
    }

    #[test]
    fn direct_objects_keep_renderer_slot_order() {
        let mut sync = SceneSync::new();
        let first = object_id(0);
        let second = object_id(1);
        let third = object_id(2);

        sync.track_object(second);
        sync.track_object(third);
        sync.track_object(first);
        assert_eq!(sync.object_order(), &[first, second, third]);

        sync.untrack_object(first);
        let replacement = ObjectId::from_parts(0, 1, 99);
        sync.track_object(replacement);
        assert_eq!(sync.object_order(), &[replacement, second, third]);
    }

    #[test]
    fn driver_repairs_order_after_failed_upsert_and_retries() {
        let mut ops = FakeOps::new();
        let mut sync = SceneSync::new();
        let mut scene = Scene::new();
        let first = scene.add_node(desc(1.0));
        let second = scene.add_node(desc(2.0));
        sync_scene(&mut ops, &mut sync, &scene).unwrap();
        let first_object = sync.binding(first).unwrap().object;
        let second_object = sync.binding(second).unwrap().object;

        let direct_object = ops.create_object(desc(9.0)).unwrap();
        sync.track_object(direct_object);
        assert_eq!(ops.created, 3);

        scene.remove_node(first);
        let replacement = scene.add_node(desc(3.0));
        assert_eq!(replacement.index(), first.index());
        assert_ne!(replacement.generation(), first.generation());
        let invalid_desc = desc_with_mesh(4.0, 99);
        let invalid = scene.add_node(invalid_desc);
        let later = scene.add_node(desc(5.0));
        ops.fail_mesh = Some(invalid_desc.mesh);

        assert_eq!(
            sync_scene(&mut ops, &mut sync, &scene),
            Err(FakeError::InvalidMesh)
        );
        let replacement_object = sync.binding(replacement).unwrap().object;
        assert_eq!(replacement_object.index(), first_object.index());
        assert_ne!(replacement_object.generation(), first_object.generation());
        assert!(sync.binding(invalid).is_none());
        assert!(sync.binding(later).is_none());
        assert_eq!(ops.create_attempts, 5);
        assert_eq!(ops.created, 4);
        assert_eq!(ops.objects.len(), 3);
        assert_eq!(
            sync.object_order(),
            &[replacement_object, second_object, direct_object]
        );
        assert!(!sync.object_order().contains(&first_object));

        ops.fail_mesh = None;
        sync_scene(&mut ops, &mut sync, &scene).unwrap();
        let invalid_object = sync.binding(invalid).unwrap().object;
        let later_object = sync.binding(later).unwrap().object;
        assert_eq!(ops.create_attempts, 7);
        assert_eq!(ops.created, 6);
        assert_eq!(ops.objects.len(), 5);
        assert_eq!(
            sync.object_order(),
            &[
                replacement_object,
                second_object,
                direct_object,
                invalid_object,
                later_object,
            ]
        );
        assert_eq!(sync.plan(&scene), SceneSyncPlan::default());
    }

    #[test]
    fn driver_switches_scenes_and_empty_sync_preserves_direct_objects() {
        let mut ops = FakeOps::new();
        let mut sync = SceneSync::new();
        let mut first_scene = Scene::new();
        let first_node = first_scene.add_node(desc(1.0));
        sync_scene(&mut ops, &mut sync, &first_scene).unwrap();
        let first_object = sync.binding(first_node).unwrap().object;
        let direct_object = ops.create_object(desc(9.0)).unwrap();
        sync.track_object(direct_object);

        let mut second_scene = Scene::new();
        let second_node = second_scene.add_node(desc(2.0));
        sync_scene(&mut ops, &mut sync, &second_scene).unwrap();
        let second_object = sync.binding(second_node).unwrap().object;
        assert_ne!(first_object, second_object);
        assert!(sync.binding(first_node).is_none());
        assert!(ops.objects.get(first_object).is_none());
        assert!(ops.objects.get(direct_object).is_some());
        assert_eq!(ops.objects.len(), 2);
        assert_eq!(sync.object_order(), &[second_object, direct_object]);

        let empty = Scene::new();
        sync_scene(&mut ops, &mut sync, &empty).unwrap();
        assert!(sync.binding(second_node).is_none());
        assert_eq!(ops.objects.len(), 1);
        assert!(ops.objects.get(direct_object).is_some());
        assert_eq!(sync.object_order(), &[direct_object]);
        assert_eq!(sync.plan(&empty), SceneSyncPlan::default());
    }

    #[test]
    fn driver_failed_switch_retains_completed_changes_and_empty_cleans_up() {
        let mut ops = FakeOps::new();
        let mut sync = SceneSync::new();
        let mut old_scene = Scene::new();
        let old_node = old_scene.add_node(desc(1.0));
        sync_scene(&mut ops, &mut sync, &old_scene).unwrap();
        let old_object = sync.binding(old_node).unwrap().object;
        let direct_object = ops.create_object(desc(9.0)).unwrap();
        sync.track_object(direct_object);

        let mut new_scene = Scene::new();
        let new_node = new_scene.add_node(desc(2.0));
        let invalid_desc = desc_with_mesh(3.0, 99);
        let invalid = new_scene.add_node(invalid_desc);
        let later = new_scene.add_node(desc(4.0));
        ops.fail_mesh = Some(invalid_desc.mesh);

        assert_eq!(
            sync_scene(&mut ops, &mut sync, &new_scene),
            Err(FakeError::InvalidMesh)
        );
        let new_object = sync.binding(new_node).unwrap().object;
        assert!(sync.binding(old_node).is_none());
        assert!(ops.objects.get(old_object).is_none());
        assert!(sync.binding(invalid).is_none());
        assert!(sync.binding(later).is_none());
        assert!(ops.objects.get(direct_object).is_some());
        assert_eq!(ops.create_attempts, 4);
        assert_eq!(ops.created, 3);
        assert_eq!(ops.objects.len(), 2);
        assert_eq!(sync.object_order(), &[new_object, direct_object]);

        let empty = Scene::new();
        sync_scene(&mut ops, &mut sync, &empty).unwrap();
        assert!(sync.binding(new_node).is_none());
        assert!(ops.objects.get(new_object).is_none());
        assert!(ops.objects.get(direct_object).is_some());
        assert_eq!(ops.objects.len(), 1);
        assert_eq!(sync.object_order(), &[direct_object]);
    }

    #[test]
    fn driver_invalid_node_blocks_later_nodes_until_removed() {
        let mut ops = FakeOps::new();
        let mut sync = SceneSync::new();
        let mut scene = Scene::new();
        let valid = scene.add_node(desc(0.5));
        let invalid_desc = desc_with_mesh(1.0, 99);
        let invalid = scene.add_node(invalid_desc);
        let later = scene.add_node(desc(2.0));
        ops.fail_mesh = Some(invalid_desc.mesh);

        assert_eq!(
            sync_scene(&mut ops, &mut sync, &scene),
            Err(FakeError::InvalidMesh)
        );
        let valid_object = sync.binding(valid).unwrap().object;
        assert_eq!(
            sync_scene(&mut ops, &mut sync, &scene),
            Err(FakeError::InvalidMesh)
        );
        assert_eq!(sync.binding(valid).unwrap().object, valid_object);
        assert_eq!(ops.create_attempts, 3);
        assert_eq!(ops.created, 1);
        assert!(sync.binding(invalid).is_none());
        assert!(sync.binding(later).is_none());
        assert_eq!(sync.object_order(), &[valid_object]);

        assert_eq!(scene.remove_node(invalid), Some(invalid_desc));
        sync_scene(&mut ops, &mut sync, &scene).unwrap();
        let later_object = sync.binding(later).unwrap().object;
        assert_eq!(ops.create_attempts, 4);
        assert_eq!(ops.created, 2);
        assert_eq!(sync.object_order(), &[valid_object, later_object]);
        assert!(sync.binding(invalid).is_none());
    }

    #[test]
    fn driver_updates_transforms_in_place_and_noops() {
        let mut ops = FakeOps::new();
        let mut sync = SceneSync::new();
        let mut scene = Scene::new();
        let node = scene.add_node(desc(1.0));
        sync_scene(&mut ops, &mut sync, &scene).unwrap();
        let object = sync.binding(node).unwrap().object;

        sync_scene(&mut ops, &mut sync, &scene).unwrap();
        assert_eq!(ops.created, 1);
        assert_eq!(ops.transform_updates, 0);

        *scene.transform_mut(node).unwrap() = desc(2.0).transform;
        sync_scene(&mut ops, &mut sync, &scene).unwrap();
        assert_eq!(sync.binding(node).unwrap().object, object);
        assert_eq!(ops.created, 1);
        assert_eq!(ops.transform_updates, 1);
        assert_eq!(
            ops.objects.get(object).unwrap().transform,
            desc(2.0).transform
        );
    }
}
