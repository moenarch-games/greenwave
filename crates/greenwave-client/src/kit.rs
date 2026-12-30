//! The models and surfaces, by the names asset-tooling gives them in two of its releases: the road
//! vehicles and the street kit. `scripts/fetch-kits.sh` fetches both.
use std::collections::BTreeMap;

use glam::{DVec3, Vec3};
use render_engine::material::StandardMaterial;
use render_engine::world::{MaterialId, MeshId, World as Drawn};
use render_engine_kits::Loader;
use render_engine_kits::lod::{LodChain, LodView, Tier};
use render_engine_kits::texture::Encoding;

use crate::camera;

pub const VEHICLES: &str = "road-vehicles.kit.tar";
pub const STREET: &str = "street.kit.tar";

/// The archives of the two releases.
pub struct Archives {
    pub vehicles: Vec<u8>,
    pub street: Vec<u8>,
}

/// A model at its levels, from the finest to the coarsest.
pub struct Model {
    meshes: Vec<MeshId>,
    levels: LodChain,
}

impl Model {
    /// The mesh to draw a copy `scale` times as large with, `distance` metres away.
    #[must_use]
    pub fn mesh(&self, distance: f32, scale: f32) -> MeshId {
        let view = LodView {
            tier: Tier::High,
            fov_y: camera::FIELD,
            scale,
        };
        self.meshes[self.levels.select(distance, view).unwrap_or(0)]
    }
}

/// A wheel's place under a vehicle.
#[derive(Clone, Copy, Debug)]
pub struct Wheel {
    pub at: Vec3,
    /// Its size, against the kit's wheel of its kind.
    pub scale: f32,
    pub radius: f32,
    pub steers: bool,
}

/// What a vehicle is put together from.
pub struct Body {
    /// Takes its owner's colour; the trim has its own.
    pub paint: MeshId,
    pub trim: MeshId,
    /// All of it, for when it is far away.
    pub far: MeshId,
    pub wheels: Vec<Wheel>,
    pub wheel: MeshId,
    /// From its middle to its front.
    pub half: f32,
    /// The middles of the lamps, on the left and on the right.
    pub tail: [Vec3; 2],
    pub head: [Vec3; 2],
}

pub struct Cyclists {
    /// Bicycle, head and hands of each kind of rider.
    pub trims: Vec<MeshId>,
    pub coat: MeshId,
    /// The legs through one turn of the cranks.
    pub legs: Vec<MeshId>,
    pub far: MeshId,
    pub wheels: Vec<Wheel>,
    pub wheel: MeshId,
    pub tail: Vec3,
}

/// The materials that are laid by the metre, and every how many metres they repeat.
#[derive(Clone, Copy)]
pub struct Surface {
    pub material: MaterialId,
    pub repeat: f64,
}

pub struct Kit {
    street: BTreeMap<String, Model>,
    bodies: BTreeMap<&'static str, Body>,
    pub cyclists: Cyclists,
    /// Metres from the tractor's middle to where the trailer hangs.
    pub coupling: f32,
    /// The materials of the vehicles and of what stands in the street.
    pub of_vehicles: MaterialId,
    pub of_things: MaterialId,
    /// A ball a metre across, for lamps that are on.
    pub lamp: MeshId,
    pub facades: Surface,
    pub tiles: Surface,
    pub flat: Surface,
    pub asphalt: Surface,
    pub paving: Surface,
    pub setts: Surface,
    pub grass: Surface,
    /// The middles of the lenses of a signal's post and of its mast, red first.
    pub post: Vec<Vec3>,
    pub mast: Vec<Vec3>,
}

/// The vehicles the game draws.
pub const BODIES: [&str; 9] = [
    "small", "saloon", "estate", "suv", "taxi", "van", "tractor", "trailer", "bus",
];
/// Windows over windows: the rows of the page of facades, from its top.
pub const ROWS: [&str; 16] = [
    "plaster",
    "plaster-ground",
    "plaster-blank",
    "school",
    "slab",
    "garage",
    "shop",
    "office",
    "glass",
    "shed",
    "shed-light",
    "church",
    "brick-blank",
    "brick",
    "brick-ground",
    "brick-blank-2",
];
/// The width of a bay and the height of a storey, and how many bays there are to a repeat.
pub const BAY: f64 = 3.0;
pub const BAYS: u32 = 16;

type Source = render_engine_kits::Kit<BTreeMap<String, Vec<u8>>>;

fn open(tar: &[u8]) -> Result<Source, String> {
    render_engine_kits::Kit::open(unpack(tar)?).map_err(|error| error.to_string())
}

fn point(of: &serde_json::Value) -> Vec3 {
    DVec3::from([0, 1, 2].map(|axis| of[axis].as_f64().unwrap_or(0.0))).as_vec3()
}

/// One piece at all its levels, and the material it wears.
fn model(
    world: &mut Drawn,
    loader: &mut Loader,
    kit: &Source,
    key: &str,
) -> Result<(Model, StandardMaterial), String> {
    let levels = kit
        .lod_chain(key)
        .ok_or_else(|| format!("the kit has no {key}"))?;
    let mut meshes = Vec::new();
    let mut material = None;
    for level in &levels.levels {
        let scene = kit
            .scene(key, &level.variant)
            .map_err(|error| error.to_string())?;
        let [part] = <[_; 1]>::try_from(scene.parts)
            .map_err(|parts| format!("{key} has {} parts, not one", parts.len()))?;
        if material.is_none() {
            let standard = loader.material(world, kit, &part.material);
            material = Some(standard.map_err(|error| error.to_string())?);
        }
        meshes.push(world.add_mesh(&part.mesh));
    }
    let material = material.ok_or_else(|| format!("{key} has no level"))?;
    Ok((Model { meshes, levels }, material))
}

impl Kit {
    /// Puts the models into `world`.
    ///
    /// # Errors
    ///
    /// If the archives are not the two kits.
    pub fn new(world: &mut Drawn, archives: &Archives) -> Result<Self, String> {
        // Colour and roughness carry these surfaces: under the open sky a gloss would veil them.
        let dull = |standard: StandardMaterial| StandardMaterial {
            reflectance: 0.2,
            ..standard
        };
        let kit = open(&archives.street)?;
        let mut loader = Loader::new(Encoding::Rgba8);
        let mut street = BTreeMap::new();
        let mut surfaces = BTreeMap::new();
        let mut thing = None;
        let keys: Vec<String> = kit.keys().map(str::to_owned).collect();
        for key in keys {
            let (made, material) = model(world, &mut loader, &kit, &key)?;
            let name = key.trim_start_matches("street.").to_owned();
            if let Some(name) = name.strip_prefix("surface.") {
                let piece = kit.piece(&key).ok_or("a surface is not described")?;
                let surface = Surface {
                    material: world.add_material(&dull(material)),
                    repeat: piece.json["repeat"].as_f64().unwrap_or(0.0),
                };
                surfaces.insert(name.to_owned(), surface);
            } else {
                thing.get_or_insert_with(|| world.add_material(&dull(material)));
                street.insert(name, made);
            }
        }
        let lenses = |key: &str| -> Vec<Vec3> {
            let piece = kit.piece(key);
            let list = piece.and_then(|piece| piece.json["lenses"].as_array().cloned());
            list.unwrap_or_default().iter().map(point).collect()
        };
        let (post, mast) = (lenses("street.signal.post"), lenses("street.signal.mast"));
        if post.len() != 3 || mast.len() != 6 {
            return Err("the kit's signals have no lenses".into());
        }
        let surface = |name: &str| {
            let found = surfaces.get(name).copied();
            found.ok_or_else(|| format!("the kit has no surface {name}"))
        };
        let surfaces = (
            surface("facades")?,
            surface("roof-tiles")?,
            surface("roof-flat")?,
            surface("asphalt")?,
            surface("paving")?,
            surface("setts")?,
            surface("grass")?,
        );

        let kit = open(&archives.vehicles)?;
        let mut loader = Loader::new(Encoding::Rgba8);
        let mut vehicle = None;
        let mut one = |world: &mut Drawn, name: &str| -> Result<MeshId, String> {
            let (made, material) = model(world, &mut loader, &kit, &format!("road.{name}"))?;
            vehicle.get_or_insert_with(|| world.add_material(&material));
            Ok(made.meshes[0])
        };
        let radius = |name: &str| {
            let piece = kit.piece(&format!("road.wheel.{name}"));
            let radius = piece.and_then(|piece| piece.json["radius"].as_f64());
            radius.ok_or_else(|| format!("the kit has no wheel {name}"))
        };
        let wheels = |key: &str, own: f64| -> Result<Vec<Wheel>, String> {
            let piece = kit.piece(key).ok_or_else(|| format!("no {key}"))?;
            let list = piece.json["wheels"].as_array();
            Ok(list
                .ok_or_else(|| format!("{key} has no wheels"))?
                .iter()
                .map(|wheel| {
                    let radius = wheel["radius"].as_f64().unwrap_or(own);
                    Wheel {
                        at: point(&wheel["at"]),
                        scale: (radius / own) as f32,
                        radius: radius as f32,
                        steers: wheel["steers"].as_bool().unwrap_or(false),
                    }
                })
                .collect())
        };
        let lamps = |key: &str, role: &str| {
            let piece = kit.piece(key);
            ["left", "right"].map(|hand| {
                piece.as_ref().map_or(Vec3::ZERO, |piece| {
                    point(&piece.json["lamps"][format!("{role}-{hand}")])
                })
            })
        };
        let (car, heavy) = (one(world, "wheel.car")?, one(world, "wheel.heavy")?);
        let lamp = one(world, "lamp")?;
        let mut bodies = BTreeMap::new();
        for name in BODIES {
            let key = format!("road.{name}.trim");
            let is_heavy = matches!(name, "tractor" | "trailer" | "bus");
            let (wheel, kind) = if is_heavy {
                (heavy, "heavy")
            } else {
                (car, "car")
            };
            let body = Body {
                paint: one(world, &format!("{name}.paint"))?,
                trim: one(world, &format!("{name}.trim"))?,
                far: one(world, &format!("{name}.far"))?,
                wheels: wheels(&key, radius(kind)?)?,
                wheel,
                half: kit
                    .piece(&format!("road.{name}.paint"))
                    .and_then(|piece| piece.bounds())
                    .map_or(2.0, |(_, high)| high.x),
                tail: lamps(&key, "tail"),
                head: lamps(&key, "head"),
            };
            bodies.insert(name, body);
        }
        let trims = ["a", "b", "c"].map(|letter| one(world, &format!("cyclist.trim-{letter}")));
        let legs = (0..12).map(|phase| one(world, &format!("cyclist.legs-{phase:02}")));
        let cyclist = kit.piece("road.cyclist.trim-a").ok_or("no cyclist")?;
        let cyclists = Cyclists {
            trims: trims.into_iter().collect::<Result<_, _>>()?,
            legs: legs.collect::<Result<_, _>>()?,
            coat: one(world, "cyclist.coat")?,
            far: one(world, "cyclist.far")?,
            wheels: wheels("road.cyclist.trim-a", radius("bicycle")?)?,
            wheel: one(world, "wheel.bicycle")?,
            tail: point(&cyclist.json["lamps"]["tail"]),
        };
        let coupling = kit
            .piece("road.tractor.trim")
            .map_or(0.0, |piece| -point(&piece.json["coupling"]).x);
        Ok(Self {
            street,
            bodies,
            cyclists,
            coupling,
            lamp,
            of_vehicles: vehicle.ok_or("the kit of vehicles is empty")?,
            of_things: thing.ok_or("the street kit is empty")?,
            facades: surfaces.0,
            tiles: surfaces.1,
            flat: surfaces.2,
            asphalt: surfaces.3,
            paving: surfaces.4,
            setts: surfaces.5,
            grass: surfaces.6,
            post,
            mast,
        })
    }

    /// What stands in the street, if the kit has one of that name.
    #[must_use]
    pub fn thing(&self, name: &str) -> Option<&Model> {
        self.street.get(name)
    }

    /// # Panics
    ///
    /// If it is none of [`BODIES`].
    #[must_use]
    pub fn body(&self, name: &str) -> &Body {
        &self.bodies[name]
    }
}

/// The files of a tar archive as asset-tooling packs them (ustar: regular files, short names).
fn unpack(tar: &[u8]) -> Result<BTreeMap<String, Vec<u8>>, String> {
    const BLOCK: usize = 512;
    let text = |field: &[u8]| {
        let end = field.iter().position(|byte| *byte == 0);
        String::from_utf8_lossy(&field[..end.unwrap_or(field.len())]).into_owned()
    };
    let mut files = BTreeMap::new();
    let mut at = 0;
    while let Some(header) = tar.get(at..at + BLOCK).filter(|header| header[0] != 0) {
        let name = text(&header[..100]);
        let size = usize::from_str_radix(text(&header[124..136]).trim(), 8)
            .map_err(|_| format!("the kit's archive is damaged at {name:?}"))?;
        at += BLOCK;
        let file = tar
            .get(at..at + size)
            .ok_or_else(|| format!("the kit's archive ends within {name:?}"))?;
        if matches!(header[156], 0 | b'0') {
            let folder = text(&header[345..500]);
            let path = if folder.is_empty() {
                name
            } else {
                format!("{folder}/{name}")
            };
            files.insert(path.trim_start_matches("./").to_owned(), file.to_vec());
        }
        at += size.next_multiple_of(BLOCK);
    }
    Ok(files)
}

/// The archives: beside the program, or where the script puts them.
///
/// # Errors
///
/// If one is in neither place.
#[cfg(not(target_arch = "wasm32"))]
pub fn read() -> Result<Archives, String> {
    const FETCHED: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../target");
    let find = |name: &str| {
        let program = std::env::current_exe().ok();
        let beside = program.map(|program| program.with_file_name(name));
        beside
            .into_iter()
            .chain([std::path::Path::new(FETCHED).join(name)])
            .find_map(|path| std::fs::read(path).ok())
            .ok_or_else(|| "the models are missing: run scripts/fetch-kits.sh".to_owned())
    };
    Ok(Archives {
        vehicles: find(VEHICLES)?,
        street: find(STREET)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use greenwave_sim::vehicle::Kind;

    #[test]
    fn the_kits_have_what_the_game_draws_and_fit_the_simulation() {
        let archives = read().expect("the kits are fetched");
        let mut world = Drawn::mirrored();
        let kit = Kit::new(&mut world, &archives).unwrap();
        for name in crate::view::THINGS {
            assert!(kit.thing(name).is_some(), "{name}");
        }
        assert!(kit.asphalt.repeat > 1.0 && kit.tiles.repeat > 1.0);
        assert_eq!(kit.cyclists.legs.len(), 12);

        let source = open(&archives.street).unwrap();
        let facades = &source.piece("street.surface.facades").unwrap().json["rows"];
        let rows: Vec<&str> = facades
            .as_array()
            .unwrap()
            .iter()
            .map(|row| row.as_str().unwrap())
            .collect();
        assert_eq!(rows, ROWS);

        // A vehicle in the picture is about as long as the one that is driven.
        let source = open(&archives.vehicles).unwrap();
        let long = |name: &str| {
            let (low, high) = source
                .piece(&format!("road.{name}"))
                .unwrap()
                .bounds()
                .unwrap();
            f64::from(high.x - low.x)
        };
        for name in ["small", "saloon", "estate", "suv", "taxi", "van"] {
            let more = long(&format!("{name}.paint")) - Kind::Car.length();
            assert!(more < Kind::Car.gap() - 0.5, "{name} is {more} m too long");
        }
        assert!(long("cyclist.trim-a") < Kind::Bicycle.length() + 0.3);
    }

    #[test]
    fn a_damaged_archive_is_refused() {
        assert!(unpack(&[b'x'; 700]).is_err());
        assert!(unpack(&[]).unwrap().is_empty());
        assert!(open(&[]).is_err());
    }
}
