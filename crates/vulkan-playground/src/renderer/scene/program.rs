use std::sync::Arc;

use ash::vk;

use crate::backend::vulkan::objects::{
    DescriptorSetLayout, Pipeline, PipelineLayout, ShaderModule,
};
use crate::backend::vulkan::{Base, PipelineDescriptor};
use crate::error::{RenderError, Result, VkResultExt};
use crate::renderer::resources::create_shader_module;
use crate::scene::{ShaderInterface, ShaderSet, ShaderStage};

use super::shader::{ReflectionModule, ShaderLayout, validate_shader};

pub(crate) struct GpuProgram {
    // The pipeline and descriptor sets retain the layouts they reference.
    // Modules remain alive through pipeline creation and program retirement.
    pipeline: Pipeline,
    pipeline_layout: Arc<PipelineLayout>,
    descriptor_set_layout: Arc<DescriptorSetLayout>,
    _vert_module: Arc<ShaderModule>,
    _frag_module: Arc<ShaderModule>,
}

impl GpuProgram {
    pub(crate) fn new(base: &Base, shaders: ShaderSet, interface: ShaderInterface) -> Result<Self> {
        shaders.validate()?;
        let ShaderSet { vertex, fragment } = shaders;
        let layout = ShaderLayout::new(interface);

        unsafe {
            let vert_code = vertex.words(ShaderStage::Vertex)?;
            let vert_reflect = ReflectionModule::new(&vert_code, ShaderStage::Vertex)?;
            let vert_entry_name =
                validate_shader(&vert_reflect, &vertex, ShaderStage::Vertex, &layout)?;
            let vert_module = create_shader_module(base, vert_code)?;

            let frag_code = fragment.words(ShaderStage::Fragment)?;
            let frag_reflect = ReflectionModule::new(&frag_code, ShaderStage::Fragment)?;
            let frag_entry_name =
                validate_shader(&frag_reflect, &fragment, ShaderStage::Fragment, &layout)?;
            let frag_module = create_shader_module(base, frag_code)?;

            let vertex_input_info = vk::PipelineVertexInputStateCreateInfo::default()
                .vertex_binding_descriptions(std::slice::from_ref(&layout.vertex_binding))
                .vertex_attribute_descriptions(&layout.vertex_attributes);
            let shader_stages_info = [
                vk::PipelineShaderStageCreateInfo::default()
                    .stage(vk::ShaderStageFlags::VERTEX)
                    .module(vert_module.handle())
                    .name(vert_entry_name.as_c_str()),
                vk::PipelineShaderStageCreateInfo::default()
                    .stage(vk::ShaderStageFlags::FRAGMENT)
                    .module(frag_module.handle())
                    .name(frag_entry_name.as_c_str()),
            ];

            let layout_info =
                vk::DescriptorSetLayoutCreateInfo::default().bindings(&layout.descriptor_bindings);
            let descriptor_set_layout = DescriptorSetLayout::new(
                &base.device_data.device,
                base.device_data
                    .device
                    .create_descriptor_set_layout(&layout_info, None)
                    .map_vk(RenderError::CreateDescriptorSetLayout)?,
            );

            let descriptor_set_layout_handle = descriptor_set_layout.handle();
            let pipeline_layout_info = vk::PipelineLayoutCreateInfo::default()
                .set_layouts(std::slice::from_ref(&descriptor_set_layout_handle))
                .push_constant_ranges(&layout.push_constant_ranges);
            let pipeline_layout = PipelineLayout::new(
                &base.device_data.device,
                base.device_data
                    .device
                    .create_pipeline_layout(&pipeline_layout_info, None)
                    .map_vk(RenderError::CreatePipelineLayout)?,
            );
            let pipeline = Pipeline::new(
                &base.device_data.device,
                base.create_pipeline(&PipelineDescriptor {
                    pipeline_layout: pipeline_layout.handle(),
                    vertex_input_info,
                    shader_stages_info: &shader_stages_info,
                })?,
                &pipeline_layout,
            );

            Ok(Self {
                pipeline,
                pipeline_layout,
                descriptor_set_layout,
                _vert_module: vert_module,
                _frag_module: frag_module,
            })
        }
    }

    pub(crate) fn descriptor_set_layout(&self) -> &Arc<DescriptorSetLayout> {
        &self.descriptor_set_layout
    }

    pub(crate) fn pipeline(&self) -> vk::Pipeline {
        self.pipeline.handle()
    }

    pub(crate) fn pipeline_layout(&self) -> vk::PipelineLayout {
        self.pipeline_layout.handle()
    }
}
