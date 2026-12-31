//! From an OpenStreetMap file to the game's own network. Tags are read in `tags`, junctions are
//! put together in `graph`, houses in `land`, bus lines in `lines`, where people cross in `walks`; what leaves here is a [`Plain`] and names no tag.

mod graph;
mod land;
mod lines;
mod scenery;
mod tags;
mod walks;

use std::collections::HashMap;
use std::io::Read;

use geo_io_osm::{
    OsmElementType, OsmElements, OsmFilterRules, OsmIncludeRules, OsmTagCondition, ReadOsmOptions,
    read_osm_elements,
};
use glam::DVec2;

use crate::network::Plain;

/// The largest file the game takes, in bytes, as it is and unpacked.
pub const LARGEST_FILE: usize = 60 << 20;
const LARGEST_UNPACKED: u64 = 160 << 20;
/// The most elements of a file it keeps, and the most links of the network made of them.
const MOST_ELEMENTS: usize = 700_000;
pub const MOST_LINKS: usize = 3_000;
/// Fewer links than this are no district.
const FEWEST_LINKS: usize = 4;

const SMALLER: &str = "Take a smaller piece: on openstreetmap.org, Export gives one of a few \
                       square kilometres.";

/// What to say to a file of more than [`LARGEST_FILE`] bytes, which need not even be read.
#[must_use]
pub fn too_large(bytes: u64) -> String {
    format!(
        "The file has {} MB, and {} MB is the most the game takes. {SMALLER}",
        bytes >> 20,
        LARGEST_FILE >> 20
    )
}

/// Metres in a degree of latitude.
const DEGREE: f64 = 111_195.0;

fn degrees(node: &geo_io_osm::OsmNode) -> DVec2 {
    DVec2::new(
        f64::from(node.coordinate.decimicro_lon) * 1e-7,
        f64::from(node.coordinate.decimicro_lat) * 1e-7,
    )
}

/// The nodes of an extract on the ground, around its middle.
struct Ground {
    at: HashMap<i64, DVec2>,
    middle: DVec2,
    scale: DVec2,
}

impl Ground {
    fn new(elements: &OsmElements) -> Self {
        let count = elements.nodes.len().max(1) as f64;
        let middle = elements.nodes.iter().map(degrees).sum::<DVec2>() / count;
        let scale = DVec2::new(DEGREE * libm::cos(middle.y.to_radians()), DEGREE);
        let empty = Self {
            at: HashMap::new(),
            middle,
            scale,
        };
        empty.with(elements)
    }

    /// The nodes of other elements on the same ground.
    fn with(&self, elements: &OsmElements) -> Self {
        let nodes = elements.nodes.iter();
        Self {
            at: nodes
                .map(|node| (node.id, (degrees(node) - self.middle) * self.scale))
                .collect(),
            ..*self
        }
    }
}

/// Reads an OpenStreetMap extract, `.osm` or `.osm.pbf`, either of them also packed with gzip.
///
/// # Errors
///
/// Why no district can be made of it, in a sentence for the player.
pub fn read(name: &str, bytes: &[u8]) -> Result<Plain, String> {
    if bytes.len() > LARGEST_FILE {
        return Err(too_large(bytes.len() as u64));
    }
    let unpacked;
    let bytes = if bytes.starts_with(&[0x1f, 0x8b]) {
        let mut all = Vec::new();
        flate2::read::MultiGzDecoder::new(bytes)
            .take(LARGEST_UNPACKED + 1)
            .read_to_end(&mut all)
            .map_err(|error| format!("The file cannot be unpacked: {error}."))?;
        if all.len() as u64 > LARGEST_UNPACKED {
            return Err(format!(
                "Unpacked, the file has more than {} MB. {SMALLER}",
                LARGEST_UNPACKED >> 20
            ));
        }
        unpacked = all;
        &unpacked[..]
    } else {
        bytes
    };
    let elements = read_osm_elements(ReadOsmOptions {
        input: bytes,
        filter: wanted(),
        max_elements: MOST_ELEMENTS,
    })
    .map_err(|error| {
        let error = error.to_string();
        if error.contains("matching elements") {
            format!("The file holds more than the game takes. {SMALLER}")
        } else {
            format!("This is no OpenStreetMap file the game can read: {error}.")
        }
    })?;
    let ground = Ground::new(&elements);
    let mut plain = graph::network(&elements, &ground)?;
    if plain.links.len() < FEWEST_LINKS {
        return Err("There are no roads in this file that lead anywhere.".into());
    }
    if plain.links.len() > MOST_LINKS {
        return Err(format!(
            "The file has {} stretches of road, and {MOST_LINKS} is the most the game takes. {SMALLER}",
            plain.links.len()
        ));
    }
    land::settle(&elements, &ground, &mut plain);
    // On the same ground, or the houses would stand beside their roads. Without it the game is only
    // plainer, and without buses.
    drop(elements);
    if let Some(elements) = everything(bytes) {
        let ground = ground.with(&elements);
        lines::find(&elements, &ground, &mut plain);
        walks::find(&elements, &ground, &mut plain);
        scenery::look(&elements, &ground, &mut plain);
    }
    plain.name = name.to_owned();
    Ok(plain)
}

/// All there is in the file, for its bus lines and the picture.
fn everything(bytes: &[u8]) -> Option<OsmElements> {
    read_osm_elements(ReadOsmOptions {
        input: bytes,
        // Bus lines are relations, which a filter leaves out that does not ask for them.
        filter: OsmFilterRules {
            types: Some(TYPES.to_vec()),
            ..OsmFilterRules::default()
        },
        max_elements: 2 * MOST_ELEMENTS,
    })
    .ok()
}

const TYPES: [OsmElementType; 3] = [
    OsmElementType::Node,
    OsmElementType::Way,
    OsmElementType::Relation,
];

fn wanted() -> OsmFilterRules {
    let having = |key: &str| OsmTagCondition {
        key: key.into(),
        exists: Some(true),
        value: None,
        values: None,
        regex: None,
        negate: false,
    };
    OsmFilterRules {
        types: Some(TYPES.to_vec()),
        include: Some(OsmIncludeRules {
            any: [
                "highway",
                "building",
                "landuse",
                "restriction",
                "shop",
                "office",
            ]
            .map(having)
            .to_vec(),
            all: Vec::new(),
        }),
        ..OsmFilterRules::default()
    }
}
