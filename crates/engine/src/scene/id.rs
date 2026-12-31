pub(crate) trait ResourceId: Copy {
    fn from_parts(index: usize, generation: u64, owner: u64) -> Self;
    fn index(self) -> usize;
    fn generation(self) -> u64;
    fn owner(self) -> u64;
}

macro_rules! resource_id {
    ($name:ident, $description:literal) => {
        #[doc = $description]
        #[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
        pub struct $name {
            index: usize,
            generation: u64,
            owner: u64,
        }

        impl ResourceId for $name {
            fn from_parts(index: usize, generation: u64, owner: u64) -> Self {
                Self {
                    index,
                    generation,
                    owner,
                }
            }

            fn index(self) -> usize {
                self.index
            }

            fn generation(self) -> u64 {
                self.generation
            }

            fn owner(self) -> u64 {
                self.owner
            }
        }
    };
}

resource_id!(MeshId, "Opaque identifier for a renderer-owned mesh.");
resource_id!(
    ObjectId,
    "Opaque identifier for a renderer-owned scene object."
);
resource_id!(NodeId, "Opaque identifier for a node in a CPU-owned scene.");
resource_id!(TextureId, "Opaque identifier for a renderer-owned texture.");
resource_id!(
    UiTextureId,
    "Opaque identifier for a renderer-owned user-interface texture."
);
resource_id!(
    ShaderProgramId,
    "Opaque identifier for a renderer-owned shader program."
);
resource_id!(
    MaterialId,
    "Opaque identifier for a renderer-owned material."
);
