//! The maps that the player can choose from.

pub(crate) struct Map {
    /// The name that the game knows the map by.
    pub(crate) name: &'static str,
    pub(crate) title: &'static str,
    /// Shown behind the controls, at twice the window's size for sharp screens.
    pub(crate) picture: &'static [u8],
}

/// The first map is the default.
pub(crate) const MAPS: [Map; 2] = [
    Map {
        name: "dream_garden",
        title: "DREAM GARDEN",
        picture: include_bytes!("../assets/garden.jpg"),
    },
    Map {
        name: "space_station",
        title: "SPACE STATION",
        picture: include_bytes!("../assets/station.jpg"),
    },
];
