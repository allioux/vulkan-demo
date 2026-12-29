use std::error::Error;
use std::fs;

use shaderc::{self, ShaderKind};

fn shader_kind_to_ext(shader_kind: ShaderKind) -> Option<String> {
    match shader_kind {
        ShaderKind::Vertex => Some("vert".to_string()),
        ShaderKind::Fragment => Some("frag".to_string()),
        _ => None,
    }
}

fn main() -> Result<(), Box<dyn Error>> {
    let compiler = shaderc::Compiler::new()?;

    for entry in fs::read_dir("shaders")? {
        let entry = entry?;

        if entry.file_type()?.is_file() {
            let path = entry.path();

            let shader_kind =
                path.extension()
                    .and_then(|ext| match ext.to_string_lossy().as_ref() {
                        "vert" => Some(ShaderKind::Vertex),
                        "frag" => Some(ShaderKind::Fragment),
                        _ => None,
                    });

            if let Some(shader_kind) = shader_kind {
                let source = fs::read_to_string(&path)?;
                let path_str = path.to_str().ok_or("Shader path is not valid UTF-8")?;

                let binary_result =
                    compiler.compile_into_spirv(&source, shader_kind, path_str, "main", None)?;

                let path_without_ext = path.with_extension("");
                let file_name = path_without_ext
                    .file_name()
                    .and_then(|name| name.to_str())
                    .ok_or("Shader filename is not valid UTF-8")?;
                let mut new_path = path
                    .parent()
                    .ok_or("Shader path has no parent directory")?
                    .to_owned();
                new_path.push(format!(
                    "{}_{}.spv",
                    file_name,
                    shader_kind_to_ext(shader_kind).ok_or("Unsupported shader kind")?
                ));

                fs::write(new_path, binary_result.as_binary_u8())?;
            }
        }
    }

    Ok(())
}
