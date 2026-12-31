use crate::renderer::retirement::RetirementQueue;

use super::material::GpuMaterial;
use super::mesh::GpuMesh;
use super::object::GpuObject;
use super::program::GpuProgram;
use crate::backend::Texture as GpuTexture;

pub(crate) struct Retirements<
    Object = GpuObject,
    Material = GpuMaterial,
    Program = GpuProgram,
    Texture = GpuTexture,
    Mesh = GpuMesh,
> {
    // Dependents drop before the resources they reference.
    objects: RetirementQueue<Object>,
    materials: RetirementQueue<Material>,
    programs: RetirementQueue<Program>,
    textures: RetirementQueue<Texture>,
    meshes: RetirementQueue<Mesh>,
}

impl<Object, Material, Program, Texture, Mesh>
    Retirements<Object, Material, Program, Texture, Mesh>
{
    pub(crate) fn new(in_flight_frames: u32) -> Self {
        Self {
            objects: RetirementQueue::new(in_flight_frames),
            materials: RetirementQueue::new(in_flight_frames),
            programs: RetirementQueue::new(in_flight_frames),
            textures: RetirementQueue::new(in_flight_frames),
            meshes: RetirementQueue::new(in_flight_frames),
        }
    }

    pub(crate) fn retire_object(&mut self, object: Object) {
        self.objects.retire(object);
    }

    pub(crate) fn retire_material(&mut self, material: Material) {
        self.materials.retire(material);
    }

    pub(crate) fn retire_program(&mut self, program: Program) {
        self.programs.retire(program);
    }

    pub(crate) fn retire_texture(&mut self, texture: Texture) {
        self.textures.retire(texture);
    }

    pub(crate) fn retire_mesh(&mut self, mesh: Mesh) {
        self.meshes.retire(mesh);
    }

    pub(crate) fn reclaim_slot(&mut self, frame_index: usize) {
        // Dependencies are retired only after their dependents. They therefore
        // retain every slot where an older retired dependent can still remain,
        // so this order drops dependents first even with staggered reclamation.
        self.objects.reclaim_slot(frame_index);
        self.materials.reclaim_slot(frame_index);
        self.programs.reclaim_slot(frame_index);
        self.textures.reclaim_slot(frame_index);
        self.meshes.reclaim_slot(frame_index);
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use crate::renderer::retirement::reclaim_completed_slots;

    use super::*;

    struct DropEvent<'a> {
        name: &'static str,
        events: &'a RefCell<Vec<&'static str>>,
    }

    impl<'a> DropEvent<'a> {
        fn new(name: &'static str, events: &'a RefCell<Vec<&'static str>>) -> Self {
            Self { name, events }
        }
    }

    impl Drop for DropEvent<'_> {
        fn drop(&mut self) {
            self.events.borrow_mut().push(self.name);
        }
    }

    fn assert_events(events: &RefCell<Vec<&'static str>>, expected: &[&str]) {
        assert_eq!(events.borrow().as_slice(), expected);
    }

    #[test]
    fn back_to_back_retirement_drops_dependents_first() {
        let events = RefCell::new(Vec::new());
        let mut retirements = Retirements::new(2);
        retirements.retire_object(DropEvent::new("object", &events));
        retirements.retire_material(DropEvent::new("material", &events));
        retirements.retire_program(DropEvent::new("program", &events));
        retirements.retire_texture(DropEvent::new("texture", &events));
        retirements.retire_mesh(DropEvent::new("mesh", &events));

        retirements.reclaim_slot(0);
        assert_events(&events, &[]);
        retirements.reclaim_slot(1);
        assert_events(
            &events,
            &["object", "material", "program", "texture", "mesh"],
        );
    }

    #[test]
    fn staggered_reclamation_preserves_dependency_lifetimes() {
        let events = RefCell::new(Vec::new());
        let mut retirements = Retirements::new(2);
        retirements.retire_object(DropEvent::new("object", &events));
        retirements.reclaim_slot(0);
        retirements.retire_material(DropEvent::new("material", &events));
        retirements.retire_program(DropEvent::new("program", &events));
        retirements.retire_texture(DropEvent::new("texture", &events));
        retirements.retire_mesh(DropEvent::new("mesh", &events));

        retirements.reclaim_slot(1);
        assert_events(&events, &["object"]);
        retirements.reclaim_slot(0);
        assert_events(
            &events,
            &["object", "material", "program", "texture", "mesh"],
        );
    }

    #[test]
    fn all_slot_reclamation_preserves_dependency_lifetimes() {
        let events = RefCell::new(Vec::new());
        let mut retirements = Retirements::new(2);
        retirements.retire_object(DropEvent::new("object", &events));
        retirements.reclaim_slot(0);
        retirements.retire_material(DropEvent::new("material", &events));
        retirements.retire_program(DropEvent::new("program", &events));
        retirements.retire_texture(DropEvent::new("texture", &events));
        retirements.retire_mesh(DropEvent::new("mesh", &events));

        let result: Result<(), ()> = reclaim_completed_slots(
            2,
            |_| Ok(true),
            |_| Ok(()),
            |frame_index| retirements.reclaim_slot(frame_index),
        );
        assert_eq!(result, Ok(()));
        assert_events(
            &events,
            &["object", "material", "program", "texture", "mesh"],
        );
    }

    #[test]
    fn dropping_retirements_drops_dependents_first() {
        let events = RefCell::new(Vec::new());
        {
            let mut retirements = Retirements::new(2);
            retirements.retire_object(DropEvent::new("object", &events));
            retirements.reclaim_slot(0);
            retirements.retire_material(DropEvent::new("material", &events));
            retirements.retire_program(DropEvent::new("program", &events));
            retirements.retire_texture(DropEvent::new("texture", &events));
            retirements.retire_mesh(DropEvent::new("mesh", &events));
        }

        assert_events(
            &events,
            &["object", "material", "program", "texture", "mesh"],
        );
    }
}
