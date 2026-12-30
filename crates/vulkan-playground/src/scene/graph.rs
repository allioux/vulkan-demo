use super::store::ResourceStore;
use super::{NodeId, ObjectDesc, Transform};

/// A CPU-owned collection of renderable nodes.
///
/// Nodes reference renderer-owned mesh and material IDs, but the scene itself contains no GPU or
/// Vulkan objects. Mesh and material assignments are fixed for a node's lifetime; remove and re-add
/// a node to change them. Use [`Scene::transform_mut`] for animation and other transform updates.
pub struct Scene {
    nodes: ResourceStore<NodeId, ObjectDesc>,
}

impl Scene {
    pub fn new() -> Self {
        Self {
            nodes: ResourceStore::new(),
        }
    }

    /// Adds a node and returns its scene-owned identifier.
    pub fn add_node(&mut self, desc: ObjectDesc) -> NodeId {
        self.nodes.insert(desc)
    }

    /// Removes a node, returning its description if the ID is still valid.
    pub fn remove_node(&mut self, id: NodeId) -> Option<ObjectDesc> {
        self.nodes.remove(id)
    }

    /// Returns a node description if the ID belongs to this scene and is still valid.
    pub fn node(&self, id: NodeId) -> Option<&ObjectDesc> {
        self.nodes.get(id)
    }

    /// Mutably borrows a node's transform if the ID belongs to this scene and is still valid.
    pub fn transform_mut(&mut self, id: NodeId) -> Option<&mut Transform> {
        self.nodes.get_mut(id).map(|node| &mut node.transform)
    }

    /// Iterates over nodes in the scene's current storage order.
    pub fn nodes(&self) -> impl Iterator<Item = (NodeId, &ObjectDesc)> + '_ {
        self.nodes.iter()
    }

    pub fn len(&self) -> usize {
        self.nodes.len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

impl Default for Scene {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use crate::scene::{MaterialId, MeshId, ResourceId};

    use super::*;

    fn desc(marker: f32) -> ObjectDesc {
        ObjectDesc {
            mesh: MeshId::from_parts(0, 0, 1),
            material: MaterialId::from_parts(0, 0, 1),
            transform: Transform {
                model: [[marker; 4]; 4],
            },
        }
    }

    #[test]
    fn adds_updates_iterates_and_removes_nodes() {
        let mut scene = Scene::new();
        assert!(scene.is_empty());

        let first = scene.add_node(desc(1.0));
        let second = scene.add_node(desc(2.0));
        assert_eq!(scene.len(), 2);
        assert_eq!(
            scene.nodes().map(|(id, _)| id).collect::<Vec<_>>(),
            vec![first, second]
        );

        *scene.transform_mut(first).expect("first node exists") = desc(3.0).transform;
        assert_eq!(scene.node(first), Some(&desc(3.0)));
        assert_eq!(scene.remove_node(first), Some(desc(3.0)));
        assert!(scene.node(first).is_none());
        assert_eq!(scene.len(), 1);
    }

    #[test]
    fn rejects_stale_and_cross_scene_ids() {
        let mut first_scene = Scene::new();
        let mut second_scene = Scene::new();
        let first = first_scene.add_node(desc(1.0));

        assert!(second_scene.node(first).is_none());
        assert!(second_scene.transform_mut(first).is_none());
        assert!(second_scene.remove_node(first).is_none());

        first_scene.remove_node(first);
        let replacement = first_scene.add_node(desc(2.0));
        assert_ne!(replacement, first);
        assert!(first_scene.node(first).is_none());
        assert_eq!(first_scene.node(replacement), Some(&desc(2.0)));
    }
}
