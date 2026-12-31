use std::{
    fs,
    path::{Path, PathBuf},
};

use shaderc::{self, ShaderKind};

#[derive(Debug, thiserror::Error)]
enum BuildError {
    #[error("Failed to create the shader compiler: {0}")]
    CreateCompiler(#[source] shaderc::Error),
    #[error("Cargo did not provide an output directory")]
    MissingOutDir,
    #[error("Required shader source is missing: {0}")]
    MissingShaderSource(&'static str),
    #[error("Failed to read the shader directory: {0}")]
    ReadShaderDirectory(#[source] std::io::Error),
    #[error("Failed to read a shader directory entry: {0}")]
    ReadShaderDirectoryEntry(#[source] std::io::Error),
    #[error("Failed to inspect a shader file: {0}")]
    InspectShaderFile(#[source] std::io::Error),
    #[error("Failed to read shader source: {0}")]
    ReadShaderSource(#[source] std::io::Error),
    #[error("Shader path is not valid UTF-8")]
    InvalidShaderPath,
    #[error("Failed to compile shader: {0}")]
    CompileShader(#[source] shaderc::Error),
    #[error("Shader filename is not valid UTF-8")]
    InvalidShaderFilename,
    #[error("Unsupported shader kind")]
    UnsupportedShaderKind,
    #[error("Failed to write the compiled shader: {0}")]
    WriteCompiledShader(#[source] std::io::Error),
}

type Result<T> = std::result::Result<T, BuildError>;

fn shader_kind_to_ext(shader_kind: ShaderKind) -> Option<String> {
    match shader_kind {
        ShaderKind::Vertex => Some("vert".to_string()),
        ShaderKind::Fragment => Some("frag".to_string()),
        _ => None,
    }
}

fn main() -> Result<()> {
    println!("cargo:rerun-if-changed=shaders");

    for source in ["shader.vert", "shader.frag"] {
        if !Path::new("shaders").join(source).is_file() {
            return Err(BuildError::MissingShaderSource(source));
        }
    }

    let out_dir = std::env::var_os("OUT_DIR")
        .map(PathBuf::from)
        .ok_or(BuildError::MissingOutDir)?;
    let compiler = shaderc::Compiler::new().map_err(BuildError::CreateCompiler)?;

    for entry in fs::read_dir("shaders").map_err(BuildError::ReadShaderDirectory)? {
        let entry = entry.map_err(BuildError::ReadShaderDirectoryEntry)?;

        if entry
            .file_type()
            .map_err(BuildError::InspectShaderFile)?
            .is_file()
        {
            let path = entry.path();

            let shader_kind =
                path.extension()
                    .and_then(|ext| match ext.to_string_lossy().as_ref() {
                        "vert" => Some(ShaderKind::Vertex),
                        "frag" => Some(ShaderKind::Fragment),
                        _ => None,
                    });

            if let Some(shader_kind) = shader_kind {
                let source = fs::read_to_string(&path).map_err(BuildError::ReadShaderSource)?;
                let path_str = path.to_str().ok_or(BuildError::InvalidShaderPath)?;

                let binary_result = compiler
                    .compile_into_spirv(&source, shader_kind, path_str, "main", None)
                    .map_err(BuildError::CompileShader)?;

                let path_without_ext = path.with_extension("");
                let file_name = path_without_ext
                    .file_name()
                    .and_then(|name| name.to_str())
                    .ok_or(BuildError::InvalidShaderFilename)?;
                let new_path = out_dir.join(format!(
                    "{}_{}.spv",
                    file_name,
                    shader_kind_to_ext(shader_kind).ok_or(BuildError::UnsupportedShaderKind)?
                ));

                fs::write(new_path, binary_result.as_binary_u8())
                    .map_err(BuildError::WriteCompiledShader)?;
            }
        }
    }

    Ok(())
}
