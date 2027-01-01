//! Plays the map's ambient sounds around the camera.

use std::collections::HashMap;
use std::path::Path;

use engine::Camera;
use eyre::{Result, WrapErr, eyre};
use kira::backend::Backend;
use kira::backend::cpal::CpalBackend;
use kira::listener::ListenerHandle;
use kira::sound::static_sound::StaticSoundData;
use kira::track::{SpatialTrackBuilder, SpatialTrackHandle};
use kira::{AudioManager, AudioManagerSettings, Decibels, Easing, Tween};
use nalgebra_glm::{Mat3, Vec3, cross, mat3_to_quat, normalize};

use crate::gltf::MapSound;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Volume {
    /// Slider position between 0 and 1.
    pub(crate) level: f32,
    pub(crate) muted: bool,
}

impl Volume {
    /// Loudness is perceived logarithmically, so squaring makes the slider feel even.
    fn decibels(self) -> Decibels {
        if self.muted || self.level <= 0.0 {
            return Decibels::SILENCE;
        }
        Decibels((40.0 * self.level.log10()).max(Decibels::SILENCE.0))
    }
}

pub(crate) struct Audio<B: Backend = CpalBackend> {
    listener: ListenerHandle,
    // Dropping a track stops its sounds.
    _tracks: Vec<SpatialTrackHandle>,
    volume: Volume,
    manager: AudioManager<B>,
}

impl Audio {
    /// Opens the default output device and starts the sounds found in `directory`.
    pub(crate) fn new(sounds: &[MapSound], directory: &Path, camera: &Camera) -> Result<Self> {
        let manager = AudioManager::new(AudioManagerSettings::default())
            .map_err(|error| eyre!("Failed to open the audio device: {error}"))?;
        Self::with_manager(manager, sounds, directory, camera)
    }
}

impl<B: Backend> Audio<B> {
    fn with_manager(
        mut manager: AudioManager<B>,
        sounds: &[MapSound],
        directory: &Path,
        camera: &Camera,
    ) -> Result<Self> {
        let volume = Volume {
            level: 0.75,
            muted: false,
        };
        manager
            .main_track()
            .set_volume(volume.decibels(), Tween::default());
        let (position, orientation) = listener_pose(camera);
        let listener = manager
            .add_listener(position, orientation)
            .wrap_err("Failed to create the audio listener")?;

        let mut files: HashMap<&str, StaticSoundData> = HashMap::new();
        let mut tracks = Vec::new();
        for sound in sounds {
            let name = sound.name.as_str();
            if !files.contains_key(name) {
                let path = directory.join(format!("{name}.flac"));
                match StaticSoundData::from_file(&path) {
                    Ok(data) => files.insert(name, data.loop_region(..)),
                    Err(error) => {
                        eprintln!("Skipping sound {}: {error}", path.display());
                        continue;
                    }
                };
            }
            let data = files[name].clone();
            let Some((near, far)) = sound.range else {
                manager
                    .play(data)
                    .map_err(|error| eyre!("Failed to play {name}: {error}"))?;
                continue;
            };
            let builder = SpatialTrackBuilder::new()
                .distances((near, far))
                // Falls slowly at first, like a large source, and to silence at `far`.
                .attenuation_function(Easing::OutPowi(3));
            let mut track = manager
                .add_spatial_sub_track(&listener, mint::Vector3::from(sound.position), builder)
                .wrap_err("Failed to create an audio track")?;
            track
                .play(data)
                .map_err(|error| eyre!("Failed to play {name}: {error}"))?;
            tracks.push(track);
        }
        Ok(Self {
            listener,
            _tracks: tracks,
            volume,
            manager,
        })
    }

    pub(crate) fn follow(&mut self, camera: &Camera) {
        let (position, orientation) = listener_pose(camera);
        self.listener.set_position(position, Tween::default());
        self.listener.set_orientation(orientation, Tween::default());
    }

    pub(crate) fn volume(&self) -> Volume {
        self.volume
    }

    pub(crate) fn set_volume(&mut self, volume: Volume) {
        if volume != self.volume {
            self.volume = volume;
            self.manager
                .main_track()
                .set_volume(volume.decibels(), Tween::default());
        }
    }
}

/// Returns the position and rotation of the ears. An unrotated listener faces -Z, with +X
/// to its right and +Y above.
fn listener_pose(camera: &Camera) -> (mint::Vector3<f32>, mint::Quaternion<f32>) {
    let eye = Vec3::from(camera.eye);
    let forward = normalize(&(Vec3::from(camera.target) - eye));
    let right = normalize(&cross(&forward, &Vec3::from(camera.up)));
    let up = cross(&right, &forward);
    let rotation = mat3_to_quat(&Mat3::from_columns(&[right, up, -forward]));
    (
        camera.eye.into(),
        mint::Quaternion {
            v: [rotation.i, rotation.j, rotation.k].into(),
            s: rotation.w,
        },
    )
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    use kira::backend::Renderer;

    use super::*;

    const RATE: u32 = 44_100;

    type SharedRenderer = Arc<Mutex<Option<Renderer>>>;

    /// Renders into memory instead of a device.
    struct Recorder(SharedRenderer);

    impl Backend for Recorder {
        type Settings = SharedRenderer;
        type Error = ();

        fn setup(renderer: SharedRenderer, _buffer: usize) -> std::result::Result<(Self, u32), ()> {
            Ok((Self(renderer), RATE))
        }

        fn start(&mut self, renderer: Renderer) -> std::result::Result<(), ()> {
            *self.0.lock().unwrap() = Some(renderer);
            Ok(())
        }
    }

    fn camera(eye: [f32; 3], direction: [f32; 3]) -> Camera {
        Camera {
            eye,
            target: std::array::from_fn(|axis| eye[axis] + direction[axis]),
            up: [0.0, 0.0, 1.0],
            fov_y_radians: 1.0,
            near_plane: 0.1,
            far_plane: 10.0,
        }
    }

    /// Returns the left and right loudness after the volume changes have settled.
    fn loudness(camera: Camera, volume: Volume) -> [f32; 2] {
        let sounds = [MapSound {
            name: "reactor".to_owned(),
            position: [0.0, 0.0, 0.0],
            range: Some((1.0, 20.0)),
        }];
        let directory = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/sounds");
        let output = SharedRenderer::default();
        let settings = AudioManagerSettings::<Recorder> {
            backend_settings: Arc::clone(&output),
            ..Default::default()
        };
        let manager = AudioManager::new(settings).unwrap();
        let mut audio = Audio::with_manager(manager, &sounds, &directory, &camera).unwrap();
        audio.set_volume(volume);
        audio.follow(&camera);

        let mut renderer = output.lock().unwrap();
        let renderer = renderer.as_mut().unwrap();
        let mut sum = [0.0; 2];
        for block in 0..200 {
            let mut samples = [0.0; 1024];
            renderer.on_start_processing();
            renderer.process(&mut samples, 2);
            if block >= 20 {
                for frame in samples.as_chunks::<2>().0 {
                    sum[0] += frame[0] * frame[0];
                    sum[1] += frame[1] * frame[1];
                }
            }
        }
        sum.map(f32::sqrt)
    }

    const FULL: Volume = Volume {
        level: 1.0,
        muted: false,
    };

    #[test]
    fn sounds_are_panned_and_fade_with_distance() {
        // The source is east of a camera that looks north, so it is on the right.
        let [left, right] = loudness(camera([-5.0, 0.0, 0.0], [0.0, 1.0, 0.0]), FULL);
        assert!(right > left * 1.5, "left {left}, right {right}");
        // Turning around swaps the sides.
        let [left, right] = loudness(camera([-5.0, 0.0, 0.0], [0.0, -1.0, 0.0]), FULL);
        assert!(left > right * 1.5, "left {left}, right {right}");

        let near = loudness(camera([0.0, -2.0, 0.0], [0.0, 1.0, 0.0]), FULL)[0];
        let far = loudness(camera([0.0, -15.0, 0.0], [0.0, 1.0, 0.0]), FULL)[0];
        let outside = loudness(camera([0.0, -30.0, 0.0], [0.0, 1.0, 0.0]), FULL)[0];
        assert!(near > far * 3.0 && far > 0.0, "near {near}, far {far}");
        assert_eq!(outside, 0.0);
    }

    #[test]
    fn volume_and_mute_change_the_output() {
        let camera = camera([0.0, -2.0, 0.0], [0.0, 1.0, 0.0]);
        let full = loudness(camera, FULL)[0];
        let half = loudness(camera, Volume { level: 0.5, ..FULL })[0];
        let muted = loudness(
            camera,
            Volume {
                muted: true,
                ..FULL
            },
        )[0];
        assert!(
            (half / full - 0.25).abs() < 0.02,
            "full {full}, half {half}"
        );
        assert_eq!(muted, 0.0);
    }

    #[test]
    fn bundled_sounds_keep_their_loop_length() {
        // Extra or missing samples would be heard in every loop.
        let directory = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/sounds");
        let mut count = 0;
        for entry in std::fs::read_dir(directory).unwrap() {
            let path = entry.unwrap().path();
            let data = StaticSoundData::from_file(&path).unwrap();
            assert_eq!(
                data.duration(),
                Duration::from_secs(16),
                "{}",
                path.display()
            );
            count += 1;
        }
        assert_eq!(count, 16);
    }
}
