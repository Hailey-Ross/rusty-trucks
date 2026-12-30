//! ROPA cloth and hair files (`private/stock/data/ropa2/<model id>.r2b`, research b1207 / b1208): one simulation mesh
//! per garment or hair part, named by the part's LOD 0 model id. Retail `Ropa_LoadFromBuffer` 828189C0 keeps the
//! counts, the particles and the distance links; the other sections are read for their sizes only.
use std::path::Path;

const MAGIC: &[u8; 13] = b"ROPA2FILE_0.5";
const HEADER: usize = 0x10;
const BODY: usize = 0x6c;
const PARTICLE: usize = 0x58;
const DRIVER: usize = 0xF0;
const LINK: usize = 0x30;

/// One cloth particle: its rest position in model space (meters, y up) and mass.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Particle {
    pub rest: [f32; 3],
    pub mass: f32,
}

impl Particle {
    /// Retail's inverse mass (b1208): 1 / mass, or 1 when the mass is below 1e-5.
    pub fn inverse_mass(&self) -> f32 {
        if self.mass >= 1e-5 { 1.0 / self.mass } else { 1.0 }
    }
}

/// A distance link between two particles, or between a particle and its driver.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Link {
    /// Keeps particles `a` and `b` between `min` and `max` apart (the disc's are their rest distance).
    Pair { a: u32, b: u32, min: f32, max: f32 },
    /// Keeps particle `particle` within `max` of its driver (0: pinned to it); driver i is particle i.
    Driver { particle: u32, min: f32, max: f32 },
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Ropa2 {
    /// The effect node's name (`RopaEffectNode1` on the disc).
    pub node: String,
    /// The shape the drivers name (the mesh's `*_hShape`, cut at 40 characters on the disc; empty if none).
    pub shape: String,
    pub particles: Vec<Particle>,
    pub links: Vec<Link>,
}

fn word(b: &[u8], at: usize) -> Result<u32, String> {
    b.get(at..at + 4).map(|w| u32::from_le_bytes(w.try_into().unwrap())).ok_or_else(|| format!("truncated at {at:#x}"))
}

fn float(b: &[u8], at: usize) -> Result<f32, String> {
    word(b, at).map(f32::from_bits)
}

fn text(b: &[u8]) -> String {
    String::from_utf8_lossy(b.split(|&c| c == 0).next().unwrap_or_default()).into_owned()
}

impl Ropa2 {
    pub fn path(asset_root: &Path, model_id: u64) -> std::path::PathBuf {
        asset_root.join(format!("private/stock/data/ropa2/0x{model_id:016x}.r2b"))
    }

    /// The file of a part, by its LOD 0 model id; `Ok(None)` when the part has no cloth.
    pub fn load(asset_root: &Path, model_id: u64) -> Result<Option<Self>, String> {
        let path = Self::path(asset_root, model_id);
        match std::fs::read(&path) {
            Ok(bytes) => Self::parse(&bytes).map(Some).map_err(|e| format!("{}: {e}", path.display())),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(format!("{}: {e}", path.display())),
        }
    }

    pub fn parse(b: &[u8]) -> Result<Self, String> {
        if !b.starts_with(MAGIC) {
            return Err("not a ROPA2FILE_0.5 file".into());
        }
        let mut h = [0usize; 10];
        for (i, v) in h.iter_mut().enumerate() {
            *v = word(b, HEADER + i * 4)? as usize;
        }
        let [particles, records, section_a, _, links, section_c, section_b, groups, groups2, drivers] = h;
        let sizes = [(records, 0x74), (section_a, 0x58), (particles, PARTICLE), (drivers, DRIVER), (links, LINK),
            (section_b, 0x18), (section_c, 0x18), (groups, 0x4C), (groups2, 0x78)];
        let mut starts = [0usize; 9];
        let mut at = BODY;
        for (i, (count, size)) in sizes.iter().enumerate() {
            starts[i] = at;
            at = count.checked_mul(*size).and_then(|n| at.checked_add(n)).ok_or("section sizes overflow")?;
        }
        if at != b.len() {
            return Err(format!("sections end at {at:#x}, file is {:#x}", b.len()));
        }
        let node = text(&b[0x38..(0x38 + 0x20).min(BODY)]);
        let shape = if drivers > 0 { text(&b[starts[3]..starts[3] + 0x40]) } else { String::new() };
        let p0 = starts[2];
        let particles = (0..particles).map(|i| {
            let r = p0 + i * PARTICLE;
            Ok(Particle { rest: [float(b, r)?, float(b, r + 4)?, float(b, r + 8)?], mass: float(b, r + 0x54)? })
        }).collect::<Result<Vec<_>, String>>()?;
        let n = particles.len() as u32;
        let links = (0..links).map(|i| {
            let r = starts[4] + i * LINK;
            let (a, kind, other, min, max) = (word(b, r + 4)?, word(b, r + 8)?, word(b, r + 0xC)?, float(b, r + 0x10)?, float(b, r + 0x14)?);
            if a >= n || other >= n {
                return Err(format!("link {i} names particle {} of {n}", a.max(other)));
            }
            match kind {
                0 => Ok(Link::Pair { a, b: other, min, max }),
                1 => Ok(Link::Driver { particle: a, min, max }),
                k => Err(format!("link {i} has kind {k}")),
            }
        }).collect::<Result<Vec<_>, String>>()?;
        Ok(Self { node, shape, particles, links })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(particles: &[[f32; 3]], links: &[(u32, u32, u32, f32, f32)]) -> Vec<u8> {
        let n = particles.len() as u32;
        let mut b = vec![0u8; BODY];
        b[..MAGIC.len()].copy_from_slice(MAGIC);
        let h = [n, n, 0, n + links.len() as u32, links.len() as u32, 0, n, 1, 0, n];
        for (i, v) in h.iter().enumerate() {
            b[HEADER + i * 4..HEADER + i * 4 + 4].copy_from_slice(&v.to_le_bytes());
        }
        b[0x38..0x38 + 15].copy_from_slice(b"RopaEffectNode1");
        b.resize(b.len() + particles.len() * 0x74, 0);
        for p in particles {
            let mut r = vec![0u8; PARTICLE];
            for (k, v) in p.iter().chain([1.0f32].iter()).enumerate() {
                r[k * 4..k * 4 + 4].copy_from_slice(&v.to_le_bytes());
            }
            r[0x54..0x58].copy_from_slice(&1.0f32.to_le_bytes());
            b.extend(r);
        }
        for i in 0..n {
            let mut r = vec![0u8; DRIVER];
            r[..12].copy_from_slice(b"shirt_hShape");
            r[0x40..0x44].copy_from_slice(&i.to_le_bytes());
            b.extend(r);
        }
        for &(a, kind, other, min, max) in links {
            let mut r = vec![0u8; LINK];
            for (k, v) in [a, kind, other].iter().enumerate() {
                r[4 + k * 4..8 + k * 4].copy_from_slice(&v.to_le_bytes());
            }
            r[0x10..0x14].copy_from_slice(&min.to_le_bytes());
            r[0x14..0x18].copy_from_slice(&max.to_le_bytes());
            b.extend(r);
        }
        b.resize(b.len() + particles.len() * 0x18 + 0x4C, 0);
        b
    }

    #[test]
    fn a_file_gives_its_particles_and_links() {
        let b = file(&[[0.0, 1.0, 0.0], [0.0, 1.5, 0.0]], &[(0, 0, 1, 0.5, 0.5), (1, 1, 1, 0.0, 0.0)]);
        let r = Ropa2::parse(&b).unwrap();
        assert_eq!(r.node, "RopaEffectNode1");
        assert_eq!(r.shape, "shirt_hShape");
        assert_eq!(r.particles[1], Particle { rest: [0.0, 1.5, 0.0], mass: 1.0 });
        assert_eq!(r.particles[1].inverse_mass(), 1.0);
        assert_eq!(r.links, [Link::Pair { a: 0, b: 1, min: 0.5, max: 0.5 }, Link::Driver { particle: 1, min: 0.0, max: 0.0 }]);
    }

    #[test]
    fn a_broken_file_is_refused() {
        let good = file(&[[0.0; 3]], &[]);
        assert!(Ropa2::parse(&good[..good.len() - 1]).is_err(), "short");
        assert!(Ropa2::parse(&file(&[[0.0; 3]], &[(0, 0, 3, 0.0, 0.0)])).is_err(), "link out of range");
        assert!(Ropa2::parse(&file(&[[0.0; 3]], &[(0, 2, 0, 0.0, 0.0)])).is_err(), "unknown kind");
        assert!(Ropa2::parse(b"ROPA2FILE_0.4").is_err());
        assert_eq!(Particle { rest: [0.0; 3], mass: 0.0 }.inverse_mass(), 1.0);
    }

    #[test]
    #[ignore]
    fn the_installed_cloth_files_parse() {
        let root = std::path::PathBuf::from(std::env::var("SKATE3_ASSET_ROOT").expect("SKATE3_ASSET_ROOT"));
        let dir = root.join("private/stock/data/ropa2");
        let (mut files, mut pairs, mut pinned) = (0, 0, 0);
        for entry in std::fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            let r = Ropa2::parse(&std::fs::read(&path).unwrap()).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
            files += 1;
            for link in &r.links {
                match *link {
                    Link::Pair { a, b, min, max } => {
                        pairs += 1;
                        let d = (0..3).map(|k| r.particles[a as usize].rest[k] - r.particles[b as usize].rest[k]).map(|x| x * x).sum::<f32>().sqrt();
                        assert!((min - d).abs() < 1e-4 && (max - d).abs() < 1e-4, "{}: link {a}-{b}", path.display());
                    }
                    Link::Driver { max, .. } => pinned += (max == 0.0) as usize,
                }
            }
        }
        assert_eq!((files, pairs, pinned), (141, 301_439, 64_247));
    }
}
