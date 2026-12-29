//! The part that runs as administrator. It is small on purpose: it listens on a pipe that one user may open, understands
//! the questions in `smooth_core::nitro` and nothing else, and can write a single setting, the performance profile.
pub mod acer;
pub mod pipe;

use smooth_core::nitro::{firmware as fw, Ask, Profile, Reading};
use std::time::Duration;

/// The firmware's own functions, as numbers.
pub trait Firmware {
    fn setting(&mut self, what: u32) -> Option<u64>;
    fn sensor(&mut self, what: u32) -> Option<u64>;
    /// Writes the profile. The answer's lowest byte is 0 if it was taken.
    fn choose(&mut self, value: u64) -> Option<u64>;
}

fn profile(f: &mut dyn Firmware) -> Option<Profile> {
    Profile::from_id(fw::setting(f.setting(fw::PROFILE)?)?)
}
fn can(f: &mut dyn Firmware) -> Vec<Profile> {
    f.setting(fw::PROFILES).and_then(fw::setting).map(Profile::in_set).unwrap_or_default()
}
fn status(f: &mut dyn Firmware) -> Option<Reading> {
    let can = can(f);
    if can.is_empty() {
        return None;
    }
    let mut sensor = |what| f.sensor(what).and_then(fw::sensor);
    // Nothing in a running laptop is at 0 °C: that is a chip that sleeps.
    let (cpu, gpu) = (sensor(fw::CPU).filter(|t| *t > 0), sensor(fw::GPU).filter(|t| *t > 0));
    let (cpu_fan, gpu_fan) = (sensor(fw::CPU_FAN), sensor(fw::GPU_FAN));
    Some(Reading { profile: profile(f), can, cpu, gpu, cpu_fan, gpu_fan })
}

/// `None` when the firmware did not do it.
pub fn answer(f: &mut dyn Firmware, ask: Ask) -> Option<Reading> {
    if let Ask::Set(p) = ask {
        if !can(f).contains(&p) || f.choose(fw::choose(p))? & 0xFF != 0 {
            return None;
        }
        // It takes a moment until it says so itself.
        for _ in 0..10 {
            if profile(f) == Some(p) {
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }
    status(f)
}

/// A laptop that exists only in memory, for tests and for working on the panel.
pub struct Pretend {
    pub profile: u8,
    pub can: u8,
    pub asleep: bool,
    pub refuses: bool,
    pub writes: Vec<u64>,
}
impl Default for Pretend {
    fn default() -> Self {
        Self { profile: 1, can: 0x53, asleep: false, refuses: false, writes: vec![] }
    }
}
impl Firmware for Pretend {
    fn setting(&mut self, what: u32) -> Option<u64> {
        match what {
            fw::PROFILE => Some((self.profile as u64) << 8),
            fw::PROFILES => Some((self.can as u64) << 8),
            _ => Some(1),
        }
    }
    fn sensor(&mut self, what: u32) -> Option<u64> {
        let v = match what {
            fw::CPU => 72,
            fw::GPU if self.asleep => 0,
            fw::GPU => 59,
            fw::CPU_FAN => 4409,
            fw::GPU_FAN => 4015,
            _ => return Some(1),
        };
        Some(v << 8)
    }
    fn choose(&mut self, value: u64) -> Option<u64> {
        self.writes.push(value);
        if self.refuses {
            return Some(1);
        }
        self.profile = (value >> 8) as u8;
        Some(0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_without_writing() {
        let mut f = Pretend::default();
        let r = answer(&mut f, Ask::Status).unwrap();
        assert_eq!(r, Reading { profile: Some(Profile::Balanced), can: Profile::ALL.to_vec(), cpu: Some(72), gpu: Some(59), cpu_fan: Some(4409), gpu_fan: Some(4015) });
        f.asleep = true;
        assert_eq!(answer(&mut f, Ask::Status).unwrap().gpu, None);
        assert!(f.writes.is_empty());
    }
    #[test]
    fn writes_only_what_the_laptop_offers() {
        let mut f = Pretend { can: 0b11, ..Default::default() };
        assert_eq!(answer(&mut f, Ask::Set(Profile::Performance)), None);
        assert!(f.writes.is_empty());
        assert_eq!(answer(&mut f, Ask::Set(Profile::Quiet)).unwrap().profile, Some(Profile::Quiet));
        assert_eq!(f.writes, [0x0B]);
        f.refuses = true;
        assert_eq!(answer(&mut f, Ask::Set(Profile::Balanced)), None);
        assert_eq!(answer(&mut f, Ask::Status).unwrap().profile, Some(Profile::Quiet));
        // A laptop that offers nothing is not one of these.
        assert_eq!(answer(&mut Pretend { can: 0, ..Default::default() }, Ask::Status), None);
    }
}
